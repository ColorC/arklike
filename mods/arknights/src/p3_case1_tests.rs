//! P3 case 1 (PC rule-spec developer test battle, deterministic mode, level
//! main_02-01, every-frame probe snapshots; evidence
//! replay trace Obt_Main_level_main_02-01.jsonl).
//!
//! (a) Every wave enemy enters Enemy.States.BornState (OnEnter ad6030:
//!     remaining = delayToBorn or 0). The first OnTick (ad6310) only
//!     switches state, so the heavy defender born on frame 94 is still at
//!     x = 3 on frame 95 and takes its first step on frame 96.
use crate::battle::{Battle, BattleOpts};
use crate::event::NullSink;
use crate::snapshot::Snapshot;
use serde_json::json;

fn main_02_01() -> Battle<NullSink> {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 5, "maxHp": 5, "meta": {"seed": 1}},
        "squad": [{"charId": "char_123_fang", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}]
    })).unwrap();
    Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap()
}

fn enemy_x(b: &Battle<NullSink>, key: &str) -> Option<f64> {
    (0..b.world.len()).find(|&u| b.world.enemy[u].is_some() && b.world.alive[u]
        && b.world.unit_meta[u].id == key).map(|u| b.world.pos[u].0.to_f64())
}

#[test]
fn wave_enemy_waits_one_born_tick_before_moving() {
    let mut b = main_02_01();
    // Device x per frame (frame 94 = enemy_born).
    let device = [(94u32, 3.0f64), (95, 3.0), (96, 3.0033), (97, 3.0091), (98, 3.0167)];
    let mut seen = Vec::new();
    while b.frame < 98 {
        b.tick();
        if let Some(&(_, want)) = device.iter().find(|(f, _)| *f == b.frame) {
            let x = enemy_x(&b, "enemy_1006_shield").expect("shield alive");
            seen.push((b.frame, x, want));
        }
    }
    assert_eq!(seen.len(), device.len(), "{seen:?}");
    for (f, x, want) in &seen {
        assert!((x - want).abs() <= 1e-4, "frame {f}: x {x} != device {want}; all {seen:?}");
    }
}

/// (b) Each enemy spawn runs Route.GetSpawnOffset twice on Map.random
/// (P3 hook trace 20261116-182049: BattleFactory.CreateEnemy, then
/// GetSpawnOffset + RandomVector2 before Enemy.set_options, then the
/// Enemy.Init call) and is placed with the second draw. Device birth
/// positions from the every-frame trace (seed 35018003).
#[test]
fn wave_spawn_uses_second_route_spawn_offset_draw() {
    let mut b = main_02_01();
    let device = [(94u32, "enemy_1006_shield", 3.0f64, 3.0f64),
        (247, "enemy_1000_gopro", 0.0703, 4.9030),
        (368, "enemy_1007_slime_2", 0.2366, 4.8629),
        (369, "enemy_1007_slime_2", -0.1150, 5.0388),
        (460, "enemy_1000_gopro", 0.1113, 4.8820)];
    let mut seen: Vec<usize> = Vec::new();
    let mut born = Vec::new();
    while b.frame < 460 {
        b.tick();
        for u in 0..b.world.len() {
            if b.world.enemy[u].is_some() && b.world.alive[u] && !seen.contains(&u) {
                seen.push(u);
                born.push((b.frame, b.world.unit_meta[u].id.clone(), b.world.pos[u].0.to_f64(), b.world.pos[u].1.to_f64()));
            }
        }
    }
    assert_eq!(born.len(), device.len(), "{born:?}");
    for ((f, id, x, y), (wf, wid, wx, wy)) in born.iter().zip(device.iter()) {
        assert_eq!((*f, id.as_str()), (*wf, *wid), "{born:?}");
        assert!((x - wx).abs() <= 1e-4 && (y - wy).abs() <= 1e-4, "frame {f} {id}: ({x}, {y}) != device ({wx}, {wy}); all {born:?}");
    }
}

/// Lethal hit accounting: Entity.SetHpInternal clamps m_hp to [0, maxHp],
/// so fang's 215 hit on a 175-hp gopro records realDelta -175 on device
/// (P3 tb9 frame 611) and leaves hp 0.
#[test]
fn lethal_hit_clamps_hp_to_zero() {
    let mut b = main_02_01();
    while b.frame < 94 { b.tick(); }
    let u = (0..b.world.len()).find(|&u| b.world.enemy[u].is_some() && b.world.alive[u]).expect("enemy") as crate::world::Uid;
    b.world.hp[u as usize] = crate::fp::Fp::from_data(175.0);
    b.deal_buff_damage(u, u, crate::fp::Fp::from_data(215.0), crate::data::DamageType::True);
    assert_eq!(b.world.hp[u as usize], crate::fp::Fp::ZERO);
}

/// (d) Enemy normal-attack pre-delay waits whole frames:
/// EasyToStartAbility._OnWaitForPreDelay -> AsyncUtil.WaitForFixedSeconds(FP)
/// , frameCnt = max(1, RoundToInt(pre / deltaPlayTime)), stepped from the
/// frame after the cast. P3 tb10: gopro#1 is blocked and casts on frame 506
/// (0.6 s pre-delay, 18 frames); its first hit (-18) lands on 525.
#[test]
fn enemy_pre_delay_waits_round_to_int_frames_after_the_cast() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 5, "maxHp": 5, "meta": {"seed": 1}},
        "squad": [{"charId": "char_123_fang", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 91, "charId": "char_123_fang", "row": 3, "col": 8, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut first_hit = None;
    while b.frame < 540 && first_hit.is_none() {
        b.tick();
        let fang = (0..b.world.len()).find(|&u| b.world.enemy[u].is_none() && b.world.alive[u]
            && b.world.unit_meta[u].id == "char_123_fang");
        if let Some(f) = fang {
            if b.world.hp[f].to_f64() < 978.0 { first_hit = Some((b.frame, b.world.hp[f].to_f64())); }
        }
    }
    assert_eq!(first_hit, Some((525, 960.0)));
}

/// (e) Deterministic battles store every SetPosition rounded to 4 decimals
/// (VisualObject._AssignLocalPosInternal ->
/// DeterministicUtil.ProcessVectorByDeterministic ->
/// _TruncateInternal(v, 4) ). First hound (uid 16) of the tb10
/// trace, every frame from its birth to the second route corner.
#[test]
fn steered_enemy_position_is_rounded_to_four_decimals_each_frame() {
    let device = [(247, 0.0703, 4.9030), (248, 0.0703, 4.9030), (249, 0.0787, 4.9036), (250, 0.0933, 4.9046), (251, 0.1125, 4.9059), (252, 0.1350, 4.9075), (253, 0.1600, 4.9095), (254, 0.1867, 4.9118), (255, 0.2148, 4.9144), (256, 0.2438, 4.9173), (257, 0.2735, 4.9204), (258, 0.3037, 4.9237), (259, 0.3343, 4.9272), (260, 0.3652, 4.9308), (261, 0.3963, 4.9345), (262, 0.4276, 4.9383), (263, 0.4590, 4.9421), (264, 0.4904, 4.9459), (265, 0.5218, 4.9498), (266, 0.5532, 4.9537), (267, 0.5847, 4.9564), (268, 0.6162, 4.9583), (269, 0.6478, 4.9596), (270, 0.6794, 4.9605), (271, 0.7110, 4.9611), (272, 0.7426, 4.9614), (273, 0.7742, 4.9615), (274, 0.8058, 4.9615), (275, 0.8375, 4.9614), (276, 0.8692, 4.9612), (277, 0.9009, 4.9610), (278, 0.9326, 4.9608), (279, 0.9643, 4.9605), (280, 0.9960, 4.9602), (281, 1.0277, 4.9599), (282, 1.0594, 4.9596), (283, 1.0911, 4.9593), (284, 1.1228, 4.9590), (285, 1.1545, 4.9587), (286, 1.1862, 4.9584), (287, 1.2179, 4.9580), (288, 1.2496, 4.9576), (289, 1.2813, 4.9572), (290, 1.3130, 4.9568), (291, 1.3447, 4.9564), (292, 1.3764, 4.9560), (293, 1.4081, 4.9556), (294, 1.4398, 4.9552), (295, 1.4715, 4.9548), (296, 1.5032, 4.9544), (297, 1.5349, 4.9540), (298, 1.5666, 4.9536), (299, 1.5983, 4.9532), (300, 1.6300, 4.9528), (301, 1.6617, 4.9524), (302, 1.6934, 4.9520), (303, 1.7251, 4.9516), (304, 1.7568, 4.9512), (305, 1.7885, 4.9508), (306, 1.8202, 4.9504), (307, 1.8519, 4.9500), (308, 1.8836, 4.9496), (309, 1.9153, 4.9504), (310, 1.9469, 4.9520), (311, 1.9785, 4.9542), (312, 2.0101, 4.9557), (313, 2.0417, 4.9567), (314, 2.0733, 4.9573), (315, 2.1049, 4.9576), (316, 2.1365, 4.9577), (317, 2.1682, 4.9577), (318, 2.1999, 4.9576), (319, 2.2316, 4.9574), (320, 2.2633, 4.9571), (321, 2.2950, 4.9568), (322, 2.3267, 4.9564), (323, 2.3584, 4.9560), (324, 2.3901, 4.9556), (325, 2.4218, 4.9552), (326, 2.4535, 4.9548), (327, 2.4852, 4.9544), (328, 2.5169, 4.9540), (329, 2.5486, 4.9536), (330, 2.5803, 4.9532)];
    let mut b = main_02_01();
    let mut got = Vec::new();
    let mut hound = None;
    while b.frame < 330 {
        b.tick();
        if hound.is_none() {
            hound = (0..b.world.len()).find(|&u| b.world.enemy[u].is_some() && b.world.unit_meta[u].id == "enemy_1000_gopro");
        }
        if let Some(u) = hound {
            let p = b.world.steer[u].expect("steered hound").pos;
            got.push((b.frame, p.x as f64, p.y as f64));
        }
    }
    assert_eq!(got.len(), device.len(), "{got:?}");
    for (g, d) in got.iter().zip(device.iter()) {
        assert_eq!(g.0, d.0);
        assert!((g.1 - d.1).abs() < 5e-6 && (g.2 - d.2).abs() < 5e-6, "frame {}: sim ({:.6}, {:.6}) device ({:.4}, {:.4})", g.0, g.1, g.2, d.1, d.2);
    }
}

/// P3 D15: a clip-less Heal skill (skcom_heal_self) holds the cast for the
/// owner's attack time with SP recovery stopped. Device (PC rule-spec c2-ardign,
/// traces/20261116-193928): skill 501 -> 537 and 1721 -> 1757; SP snapshots
/// 540: 0, 570: 1, 600: 2.
#[test]
fn clip_less_heal_skill_holds_for_the_attack_time() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 34625893}},
        "squad": [{"charId": "char_209_ardign", "evolvePhase": 0, "level": 30, "mainSkillLvl": 7, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 181, "charId": "char_209_ardign", "row": 3, "col": 8, "direction": "LEFT"}],
        "skillScript": [{"tick": 501, "charId": "char_209_ardign"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut held = Vec::new();
    let mut sp = Vec::new();
    while b.frame < 600 {
        b.tick();
        let u = (0..b.world.len()).find(|&u| b.world.alive[u] && b.world.unit_meta[u].id == "char_209_ardign");
        let Some(u) = u else { continue };
        if (500..=540).contains(&b.frame) && b.skill_cast_holds.contains_key(&(u as crate::world::Uid)) { held.push(b.frame); }
        if [540, 570, 600].contains(&b.frame) {
            sp.push((b.frame, b.skill_state(u as crate::world::Uid).unwrap().sp.to_f64()));
        }
    }
    assert_eq!((held.first().copied(), held.last().copied()), (Some(501), Some(536)), "held through 536, ended at 537");
    assert_eq!(sp, vec![(540, 0.0), (570, 1.0), (600, 2.0)]);
}

/// D16: an ActiveBuffAbility skill's attribute Buff carries the prefab
/// identity. PC rule-spec (P3 traces/20261116-230233, c3-melan, skcom_atk_up
/// level 7): buff_start `multi_atk` lifeTime 20 owner melan at 1321;
/// Buff.MarkFinish and Entity.OnBuffFinish at 1922, the
/// skill_end frame.
#[test]
fn active_buff_skill_buff_has_prefab_key_and_life() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 46811553}},
        "squad": [{"charId": "char_208_melan", "evolvePhase": 0, "level": 30, "mainSkillLvl": 7, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 91, "charId": "char_208_melan", "row": 3, "col": 8, "direction": "LEFT"}],
        "skillScript": [{"tick": 1321, "charId": "char_208_melan"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut buff = None;
    let mut live = Vec::new();
    while b.frame < 1923 {
        b.tick();
        if buff.is_none() {
            let u = (0..b.world.len()).find(|&u| b.world.alive[u] && b.world.unit_meta[u].id == "char_208_melan");
            if let Some(op) = u.and_then(|u| b.world.op[u].as_ref()) {
                buff = op.skill_buffs.iter().copied().find(|&x| b.buffs.spec_of(x).key == "multi_atk").map(|x| (b.frame, x));
            }
        }
        if let Some((_, x)) = buff {
            if [1921, 1922].contains(&b.frame) { live.push((b.frame, !b.buffs.insts[x as usize].finished)); }
        }
    }
    let (added, x) = buff.expect("multi_atk added");
    assert_eq!(added, 1321);
    assert_eq!(b.buffs.spec_of(x).life, Some(crate::fp::Fp::from_int(20)));
    assert_eq!(live, vec![(1921, true), (1922, false)]);
}

/// P3 D14: the normal-attack pre-delay waits are coroutines resumed in
/// StartCoroutine order after every unit (BattleController.OnTick ->
/// CoroutineSimulator.SimulateTick ). P3 tb10 frame 611: gopro#1
/// (cast 592, 18 frames) strikes fang -18 before fang (cast 597, 13 frames)
/// kills it (realDelta -175).
#[test]
fn same_frame_strikes_resume_in_cast_start_order() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 5, "maxHp": 5, "meta": {"seed": 1}},
        "squad": [{"charId": "char_123_fang", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 91, "charId": "char_123_fang", "row": 3, "col": 8, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let fang = |b: &Battle<NullSink>| (0..b.world.len()).find(|&u| b.world.enemy[u].is_none() && b.world.alive[u]
        && b.world.unit_meta[u].id == "char_123_fang").expect("fang");
    while b.frame < 610 { b.tick(); }
    let f = fang(&b);
    let gopro = (0..b.world.len()).filter(|&u| b.world.enemy[u].is_some() && b.world.alive[u]
        && b.world.unit_meta[u].id == "enemy_1000_gopro").min().expect("gopro#1");
    let hp0 = b.world.hp[f].to_f64();
    b.tick();
    assert_eq!(b.frame, 611);
    assert_eq!(b.world.hp[f].to_f64(), hp0 - 18.0, "gopro#1's due strike lands first");
    assert!(!b.world.alive[gopro], "fang's strike kills gopro#1 the same frame");
}

/// First frame an enemy loses HP in a scripted main_02-01 battle.
fn first_enemy_hit(squad: serde_json::Value, deploy: serde_json::Value, seed: u64) -> Option<u32> {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": seed}},
        "squad": squad, "deployScript": deploy, "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    while b.frame < 700 {
        let before: Vec<(usize, f64)> = (0..b.world.len()).filter(|&u| b.world.enemy[u].is_some() && b.world.alive[u])
            .map(|u| (u, b.world.hp[u].to_f64())).collect();
        b.tick();
        if before.iter().any(|&(u, hp)| b.world.hp[u].to_f64() < hp) { return Some(b.frame); }
    }
    None
}

fn op(id: &str) -> serde_json::Value {
    json!({"charId": id, "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0, "potentialRank": 0, "favorPoint": 0})
}

/// P3 D2/D7: SelectorTrigger.Search finds targets only when its
/// deterministic find-target ticker (period 3, Next sets
/// nextReadyFrame = frame + 3) is ready. Device (PC rule-spec main_02-01):
/// Ardign (deploy 181, trace 20261117-011511) has the gopro in range at 503
/// but enters ATTACK at 504 and hits at 520; Andreana (deploy 61, highland
/// (9,2), trace 20261117-104449) enters at 501, creates the bolt at 512 and
/// hits at 515.
#[test]
fn operator_target_search_waits_for_the_trigger_ticker() {
    assert_eq!(first_enemy_hit(json!([op("char_209_ardign"), op("char_212_ansel")]),
        json!([{"tick": 181, "charId": "char_209_ardign", "row": 3, "col": 8, "direction": "LEFT"},
               {"tick": 631, "charId": "char_212_ansel", "row": 2, "col": 9, "direction": "LEFT"}]), 54768869), Some(520));
    assert_eq!(first_enemy_hit(json!([op("char_211_adnach")]),
        json!([{"tick": 61, "charId": "char_211_adnach", "row": 2, "col": 9, "direction": "LEFT"}]), 88947615), Some(515));
}

/// P3 D17: a literal crowd-control buff whose key is a buff_table row carries
/// that row's buffKey (device c1/c2-orchid: Orchid's attack slow is
/// `sluggish`, life 0.8, override group `sluggish` since overrideKey is null).
#[test]
fn literal_sluggish_buff_has_buff_table_identity() {
    let mut b = main_02_01();
    while b.frame < 94 { b.tick(); }
    let e = (0..b.world.len()).find(|&u| b.world.enemy[u].is_some() && b.world.alive[u]).expect("enemy") as crate::world::Uid;
    let id = b.literal_cc_status(e, e, "sluggish", crate::fp::Fp::from_data(0.8)).expect("sluggish added");
    let spec = b.buffs.spec_of(id);
    assert_eq!(spec.key, "sluggish");
    assert_eq!(spec.override_key, "sluggish");
    assert!(b.literal_cc_db_keys.contains(&"stun") && !b.literal_cc_db_keys.contains(&"root"));
}

/// P3 D18: Gravel S1 (skchr_gravel_1, passive) adds its prefab Buff
/// `gravel_s_1` (life 6) whose template def_atten re-sets DEF once per
/// second by remaining / life. PC rule-spec (P3 traces/20261116-185711,
/// c1-gravel, level 30 E0, skill level 1, deployed 61): buff_start
/// gravel_s_1 lifeTime 6 at 61; snapshot DEF 582 at 90, 519.49 at 120,
/// 454.82 at 150, 390.16 at 180, 325.49 at 210, 260.82 at 240; skill_end
/// at 241.
#[test]
fn gravel_s1_defense_decays_per_second_by_remaining_ratio() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 32088950}},
        "squad": [{"charId": "char_237_gravel", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 61, "charId": "char_237_gravel", "row": 3, "col": 8, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut defs = Vec::new();
    let mut added = None;
    let mut ended = None;
    while b.frame < 250 {
        b.tick();
        let u = (0..b.world.len()).find(|&u| b.world.alive[u] && b.world.unit_meta[u].id == "char_237_gravel");
        let Some(u) = u else { continue };
        let live = b.buffs.by_owner.get(u).map(|l| l.iter().copied()
            .filter(|&x| !b.buffs.insts[x as usize].finished && b.buffs.spec_of(x).key == "gravel_s_1").count()).unwrap_or(0);
        if live > 0 && added.is_none() { added = Some(b.frame); }
        if live == 0 && added.is_some() && ended.is_none() { ended = Some(b.frame); }
        if b.frame % 30 == 0 || (b.frame >= 59 && b.frame <= 64) || (b.frame >= 88 && b.frame <= 93) {
            defs.push((b.frame, (b.world.stats[u].def.to_f64() * 100.0).round() / 100.0));
        }
    }
    eprintln!("added {added:?} ended {ended:?} defs {defs:?}");
    assert_eq!(added, Some(61));
    let _ = ended;
    let at = |f: u32| defs.iter().find(|d| d.0 == f).map(|d| d.1);
    for (f, v) in [(90, 582.0), (120, 519.49), (150, 454.82), (180, 390.16), (210, 325.49), (240, 260.82)] {
        assert_eq!(at(f), Some(v), "DEF at {f}");
    }
}

/// P3 attack speed: an ActiveBuffAbility that only adds attribute Buffs keeps
/// the Character's ordinary RangedAttack. Device (PC rule-spec main_02-01,
/// trace 20261117-114931, Orchid E0 30 S1 level 7 deployed 61 at (9,2),
/// skill 1441, attack speed 100 -> 125): the cast started before the skill
/// creates `projectile_orchid` at 1443; its target escapes at 1479, the next
/// target's bolt is created at 1511, then one every 47 frames (period
/// 1.9 / 1.25 = 1.52 s: ceil(45.6) + 1): 1558, 1605, 1652, 1699. The first
/// two frames also depend on the face-flip and escape timing (open items),
/// so this pins the skill's ordinary bolts and their period.
#[test]
fn attribute_only_active_skill_keeps_the_ranged_normal_attack() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 92829573}},
        "squad": [{"charId": "char_278_orchid", "evolvePhase": 0, "level": 30, "mainSkillLvl": 7, "skillIndex": 0, "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 61, "charId": "char_278_orchid", "row": 2, "col": 9, "direction": "LEFT"}],
        "skillScript": [{"tick": 1441, "charId": "char_278_orchid"}], "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut seen = std::collections::HashSet::new();
    let mut created = Vec::new();
    while b.frame < 1720 {
        b.tick();
        for p in &b.projectiles {
            if seen.insert(p.id) && b.frame >= 1430 { created.push(b.frame); }
        }
    }
    assert_eq!(created.len(), 6, "{created:?}");
    let gaps: Vec<u32> = created.windows(2).skip(1).map(|w| w[1] - w[0]).collect();
    assert_eq!(gaps, vec![47, 47, 47, 47], "{created:?}");
}

/// P3 D19: Gravel's normal attack is a MultiMeleeAttack with
/// `_additionalTimes` 1 and `_splitDamage`: two spells on the clip's two
/// OnAttack events (0.4 / 0.6 s), each with half the attack, only the first
/// recovering SP. PC rule-spec (P3 traces/20261116-185711, c1-gravel, ATK 229):
/// gopro#1 takes 114.5 at 513 (ignoreForSp false) and 114.5 at 519
/// (ignoreForSp true).
#[test]
fn gravel_multi_melee_attack_splits_into_two_spells() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 32088950}},
        "squad": [{"charId": "char_237_gravel", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 61, "charId": "char_237_gravel", "row": 3, "col": 8, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut prev: std::collections::BTreeMap<usize, f64> = Default::default();
    let mut hits = Vec::new();
    while b.frame < 530 {
        b.tick();
        for u in 0..b.world.len() {
            if b.world.enemy[u].is_none() || b.world.unit_meta[u].id != "enemy_1000_gopro" { continue; }
            let hp = b.world.hp[u].to_f64();
            if let Some(&p) = prev.get(&u) { if hp < p { hits.push((b.frame, u, p - hp)); } }
            prev.insert(u, hp);
        }
    }
    let first = hits.first().map(|h| h.1);
    let on_first: Vec<(u32, f64)> = hits.iter().filter(|h| Some(h.1) == first).map(|h| (h.0, h.2)).collect();
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    assert_eq!(on_first, vec![(513, 114.5), (519, 114.5)]);
}

/// P3 D22: Kroos S1 (skchr_kroos_1, ReplacementSkill + MultiRangedAttack,
/// `_additionalTimes` 1, `_triggerDelta` 0.05, projectile_crossbow) is the
/// native replacement attack, not a literal burst at cast time. Device
/// (PC rule-spec main_02-01, Kroos S1 lv7 deployed 61 at (2,9), trace
/// 20261117-110815): skill_start at 744, the MultiRangedAttack creates its
/// bolts at 758 and 760, and they hit the second gopro for 323.4 and the
/// remaining 265.6 (kill). The hit frames (device 761/762) belong to the
/// projectile flight, not to this host.
#[test]
fn kroos_s1_shoots_its_replacement_bolts() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 90352528}},
        "squad": [{"charId": "char_124_kroos", "evolvePhase": 0, "level": 30, "mainSkillLvl": 7, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 61, "charId": "char_124_kroos", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut prev: std::collections::BTreeMap<usize, f64> = Default::default();
    let mut seen = std::collections::BTreeSet::new();
    let (mut created, mut hits) = (Vec::new(), Vec::new());
    while b.frame < 770 {
        b.tick();
        for p in &b.projectiles {
            if seen.insert(p.id) && b.frame >= 740 { created.push(b.frame); }
        }
        for u in 0..b.world.len() {
            if b.world.enemy[u].is_none() { continue; }
            let hp = b.world.hp[u].to_f64();
            if let Some(&p) = prev.get(&u) { if hp < p && b.frame >= 740 { hits.push(((p - hp) * 10.0).round() / 10.0); } }
            prev.insert(u, hp);
        }
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    assert_eq!(created, vec![758, 760]);
    assert_eq!(hits, vec![323.4, 265.6]);
}

/// P3 D20 (PC c6-texas, 20261117-185958): texas (E0 30) at (3,8) on 2-01.
/// Each first attack of a state entry plays Attack_Begin as a
/// WaitForFixedSeconds of its own (10.50001 -> 11 frames) before the oneshot
/// clip, stepped on that frame (event 9.8 -> 10 - 1 frames): device casts
/// 501 / 713, hits 521 / 733 (the summed 20.3 frames rounded up gave 522 / 734).
#[test]
fn texas_first_attack_waits_the_begin_clip_in_whole_frames() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 118657405}},
        "squad": [{"charId": "char_102_texas", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 91, "charId": "char_102_texas", "row": 3, "col": 8, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut prev: std::collections::BTreeMap<usize, f64> = Default::default();
    let mut hits = Vec::new();
    while b.frame < 740 {
        b.tick();
        for u in 0..b.world.len() {
            if b.world.enemy[u].is_none() { continue; }
            let hp = b.world.hp[u].to_f64();
            if let Some(&p) = prev.get(&u) { if hp < p { hits.push(b.frame); } }
            prev.insert(u, hp);
        }
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    assert_eq!(hits.first().copied(), Some(521));
    assert!(hits.contains(&733), "{hits:?}");
}

/// P3 D20 (PC c7-absin, 20261117-194911): absin (E0 30) at (2,9) on 2-01,
/// first attack cast 501, projectile 522: begin 4.528 -> 5 frames, oneshot
/// event 16.302 -> 17 - 1 frames (one frame less than the summed ceil would
/// give for texas, the same 21 here).
#[test]
fn absin_first_attack_emits_after_the_begin_clip() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 121610015}},
        "squad": [{"charId": "char_405_absin", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 361, "charId": "char_405_absin", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    let mut created = Vec::new();
    while b.frame < 530 {
        b.tick();
        for p in &b.projectiles {
            if seen.insert(p.id) { created.push(b.frame); }
        }
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    assert_eq!(created.first().copied(), Some(522));
}

/// Enemy.AttackWrapper.SearchTarget ad3d50 -> SelectorTrigger.Search a95730:
/// an enemy's range search also waits for the trigger's find-target ticker
/// (period 3). PC c6-ardign (20261117-192616): enemy_1028_mocock (born
/// 2672) has Ardign in range from 3104 but enters ATTACK at 3106, and
/// again at 3188 / 3270 / 3352 after each 2.7 s cooldown.
#[test]
fn enemy_range_search_waits_for_the_trigger_ticker() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 120235686}},
        "squad": [op("char_209_ardign"), op("char_212_ansel")],
        "deployScript": [{"tick": 181, "charId": "char_209_ardign", "row": 3, "col": 8, "direction": "LEFT"},
                         {"tick": 631, "charId": "char_212_ansel", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut entered = Vec::new();
    let mut last = std::collections::HashMap::new();
    while b.frame < 3360 {
        b.tick();
        for u in 0..b.world.len() {
            let Some(e) = b.world.enemy[u] else { continue };
            if b.level.enemies[e.template as usize].prefab != "enemy_1028_mocock" || !b.world.alive[u] { continue; }
            let st = b.world.esm[u].state;
            if st == crate::enemy_sm::ATTACK && last.get(&u) != Some(&st) { entered.push(b.frame); }
            last.insert(u, st);
        }
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    assert_eq!(entered, vec![3106, 3188, 3270, 3352]);
}

/// PC c6-ardign (20261117-192616): enemy_1028_mocock's projectile_mocock
/// (ParacurveMovement) leaves the Muzzle BoneFollower posed in its Attack
/// clip (SingleSpineAnimator.GetMountPoint; the bone at the
/// OnAttack event 0.7333: +(0.38008, 0.405687, -0.409693) facing right).
/// Device: created 3129 / 3211 / 3293, last ticks 3139 / 3218 / 3297
/// (reached at the next), tick 3130 at (7.132699966, 4.705500126). The
/// fourth shot (3375, at Ansel on the raised tile (9, 2)) leaves the same
/// muzzle (its ticks match in x / y) but the device reaches one tick earlier
/// (last tick 3383, here 3384): the target height is not in the trace
/// (projectile_tick logs x / y only), registered as a P3 evidence request.
#[test]
fn mocock_shot_leaves_the_muzzle_bone() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 120235686}},
        "squad": [op("char_209_ardign"), op("char_212_ansel")],
        "deployScript": [{"tick": 181, "charId": "char_209_ardign", "row": 3, "col": 8, "direction": "LEFT"},
                         {"tick": 631, "charId": "char_212_ansel", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut spans: Vec<(u32, u32, u32)> = Vec::new();
    let mut second_tick = None;
    while b.frame < 3390 {
        b.tick();
        for p in &b.projectiles {
            let Some(src) = p.source else { continue };
            let Some(e) = b.world.enemy[src as usize] else { continue };
            if b.level.enemies[e.template as usize].prefab != "enemy_1028_mocock" { continue; }
            assert!(p.flight.is_some(), "3-D flight");
            match spans.iter_mut().find(|s| s.0 == p.id) {
                Some(s) => {
                    s.2 = b.frame;
                    if s.1 + 1 == b.frame && second_tick.is_none() { second_tick = Some((p.pos.0.as_f32(), p.pos.1.as_f32())); }
                }
                None => spans.push((p.id, b.frame, b.frame)),
            }
        }
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let got: Vec<(u32, u32)> = spans.iter().map(|s| (s.1, s.2)).collect();
    assert_eq!(got[..3], [(3129, 3139), (3211, 3218), (3293, 3297)]);
    assert_eq!(got[3].0, 3375);
    let (x, y) = second_tick.unwrap();
    assert!((x - 7.132699966).abs() < 1e-3 && (y - 4.705500126).abs() < 1e-3, "{x} {y}");
}

/// PC c7-absin (20261117-194911): the ThreePartOneshotAnimation shot leaves
/// the F_Muzzle bone posed in its oneshot clip (Attack_Loop), with the
/// FaceSwitcher x mirrored on the left (SpineAnimator.DoUpdateFaceSign
/// ): created 522, tick 523 at (8.058799744, 2.701999903), reached
/// and hit 524 (the 2-D flight from the unit hit at 525).
#[test]
fn absin_shot_leaves_the_oneshot_clip_muzzle() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 121610015}},
        "squad": [{"charId": "char_405_absin", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 361, "charId": "char_405_absin", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut first = None;
    let mut seen = Vec::new();
    while b.frame < 526 {
        b.tick();
        if first.is_none() { first = b.projectiles.first().map(|p| p.id); }
        if let Some(p) = first.and_then(|id| b.projectiles.iter().find(|p| p.id == id)) {
            assert!(p.flight.is_some(), "3-D flight");
            seen.push((b.frame, p.pos.0.as_f32(), p.pos.1.as_f32()));
        }
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    assert_eq!(seen.iter().map(|s| s.0).collect::<Vec<_>>(), vec![522, 523], "{seen:?}");
    let (_, x, y) = seen[1];
    assert!((x - 8.058799744).abs() < 1e-3 && (y - 2.701999903).abs() < 1e-3, "{seen:?}");
}

/// P3 D19b (PC c1-gravel, 20261116-185711): gravel (E0 30, atk 229) splits
/// her normal attack in two spells (MeleeModifierSplitter); each carries half
/// of the calculated damage, after defence: vs enemy_1002_nsabr (def 100)
/// device 1814 / 1820 settle 64.5 each = (229 - 100) / 2 (not 229/2 - 100 = 14.5).
#[test]
fn gravel_split_halves_the_damage_after_defence() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 32088950}},
        "squad": [{"charId": "char_237_gravel", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 61, "charId": "char_237_gravel", "row": 3, "col": 8, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut prev: std::collections::BTreeMap<usize, f64> = Default::default();
    let mut drops = Vec::new();
    while b.frame < 1825 {
        b.tick();
        for u in 0..b.world.len() {
            if b.world.enemy[u].is_none() { continue; }
            let hp = b.world.hp[u].to_f64();
            if let Some(&p) = prev.get(&u) {
                if hp < p && b.frame >= 1810 && b.world.unit_meta[u].id == "enemy_1002_nsabr" {
                    drops.push(((p - hp) * 10.0).round() / 10.0);
                }
            }
            prev.insert(u, hp);
        }
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    assert!(!drops.is_empty() && drops.iter().all(|d| *d == 64.5), "{drops:?}");
}

/// The obstacle-avoidance centre is the cursor locator: CalculateIsHanging
/// (rule-spec ) reads Enemy.get_offsetMapPosition  =
/// DirectionCursor.GetLocatorPosition  = mapPosition + locator
/// offset (-spawn offset). P3 c5 Durin (traces/20261117-114343): the second
/// hound spawns at (0.1113, 4.8820); its centre leaves column 0 on the 483
/// avoidance tick (map x 0.6884 - 0.1113), not on the 480 one (map x 0.5942).
#[test]
fn obstacle_avoidance_centre_is_the_cursor_locator() {
    let device = [(478, 0.5628, 4.9288), (479, 0.5942, 4.9327), (480, 0.6256, 4.9366), (481, 0.6570, 4.9404), (482, 0.6884, 4.9442), (483, 0.7199, 4.9477), (484, 0.7514, 4.9510), (485, 0.7829, 4.9541), (486, 0.8145, 4.9562), (487, 0.8461, 4.9576), (488, 0.8777, 4.9585), (489, 0.9093, 4.9591), (490, 0.9409, 4.9594)];
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 92481449}},
        "squad": [{"charId": "char_501_durin", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 121, "charId": "char_501_durin", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut hounds: Vec<usize> = Vec::new();
    let mut got = Vec::new();
    while b.frame < 490 {
        b.tick();
        for u in 0..b.world.len() {
            if b.world.enemy[u].is_some() && b.world.unit_meta[u].id == "enemy_1000_gopro" && !hounds.contains(&u) { hounds.push(u); }
        }
        if b.frame >= 478 {
            let p = b.world.steer[hounds[1]].expect("second hound").pos;
            got.push((b.frame, p.x as f64, p.y as f64));
        }
    }
    for (g, d) in got.iter().zip(device.iter()) {
        assert_eq!(g.0, d.0);
        assert!((g.1 - d.1).abs() < 5e-6 && (g.2 - d.2).abs() < 5e-6, "frame {}: sim ({:.6}, {:.6}) device ({:.4}, {:.4})", g.0, g.1, g.2, d.1, d.2);
    }
    assert_eq!(got.len(), device.len());
}

/// P3 D23: Enemy.OnTick runs DirectionCursor.OnTick (CheckReached ->
/// _MoveNext) after the FSM move of the same frame. PC c6-adnach
/// (20261117-190614, seed 119033456): the two slimes' distToExit stays the
/// integer node distance 2 until their cursor advances -- uid18 at 900
/// (2.026308537, at (7.8587, 3.0653)), uid17 at 901 (2.025124073).
#[test]
fn enemy_cursor_advances_in_the_frame_it_reaches_the_checkpoint() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 119033456}},
        "squad": [{"charId": "char_211_adnach", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 61, "charId": "char_211_adnach", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    // (frame, rounded x, distance) of each slime while its distance is fractional.
    let mut first: std::collections::BTreeMap<usize, (u32, f64, f64)> = Default::default();
    while b.frame < 902 {
        b.tick();
        if b.frame < 880 { continue; }
        for u in 0..b.world.len() {
            if b.world.enemy[u].is_none() || !b.world.alive[u] || b.world.unit_meta[u].id != "enemy_1007_slime_2" { continue; }
            let rd = b.remaining_distance(u as crate::world::Uid).to_f64();
            if rd < 3.0 && rd.fract() != 0.0 && !first.contains_key(&u) {
                first.insert(u, (b.frame, (b.world.pos[u].0.to_f64() * 1e4).round() / 1e4, rd));
            }
        }
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let got: Vec<_> = first.values().copied().collect();
    assert_eq!(got.len(), 2, "{got:?}");
    let lead = got.iter().find(|g| g.1 == 7.8587).expect("uid18 twin");
    assert_eq!(lead.0, 900, "{got:?}");
    assert!((lead.2 - 2.026308537).abs() < 1e-5, "{got:?}");
    assert!(got.iter().any(|g| g.0 == 901 && g.1 != 7.8587), "{got:?}");
}

/// Native mainSkillIndex -1 (PC c6-texas 20261117-185958 playerDataList:
/// `mainSkillIndex: -1`): the operator is deployed without a main skill, so
/// it never casts (the device trace has no skill_start; with index 0 the sim
/// cast Texas S1 at 1112).
#[test]
fn skill_index_minus_one_deploys_without_a_main_skill() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 1}},
        "squad": [{"charId": "char_102_texas", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": -1,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 61, "charId": "char_102_texas", "row": 3, "col": 8, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    assert_eq!(s.squad[0].skill_index, crate::snapshot::NO_SKILL);
    assert_eq!(serde_json::to_value(&s.squad[0]).unwrap()["skillIndex"], json!(-1));
    let b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    assert!(b.ops[0].skill.is_none());
}

/// The post-delay wait of a normal attack is a coroutine
/// (EasyToStartAbility.OnWaitForPostDelay f9bf30 / RangedAttack f6b040):
/// its end and the chained next cast run in CoroutineSimulator.SimulateTick,
/// after every unit (BattleController.OnTick ). P3 c8 Adnachiel
/// (traces/20261117-213039, attack time = clip, every cast chained): the
/// first cast on a target (1251, from the unit's own tick) faces the slime's
/// previous-frame position; the chained 1341 / 1371 casts face its position
/// of the same frame, and 1371 (x 0.2082 > 0.2) turns her right.
#[test]
fn chained_attack_casts_face_the_targets_position_after_every_unit() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 127698076}},
        "squad": [{"charId": "char_211_adnach", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0, "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 61, "charId": "char_211_adnach", "row": 2, "col": 9, "direction": "LEFT"}], "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    use crate::facing::Direction;
    let device = [(1251u32, (-1.584400177f32, 1.591399908f32), Direction::Left),
        (1341, (-0.2927999496, 1.053999901), Direction::Left),
        (1371, (0.2082004547, 1.055399895), Direction::Right)];
    let mut seen = Vec::new();
    while b.frame < 1371 {
        b.tick();
        if let Some(&(f, want, lr)) = device.iter().find(|d| d.0 == b.frame) {
            let u = (0..b.world.len()).find(|&u| b.world.unit_meta[u].id == "char_211_adnach").expect("adnach");
            let nf = b.world.native_facing[u];
            seen.push((f, nf.face_to, nf.face_l_or_r));
            assert!((nf.face_to.0 - want.0).abs() < 1e-6 && (nf.face_to.1 - want.1).abs() < 1e-6, "frame {f}: {seen:?}");
            assert_eq!(nf.face_l_or_r, lr, "frame {f}: {seen:?}");
        }
    }
    assert_eq!(seen.len(), device.len(), "{seen:?}");
}

/// P3 D24 (c9 Adnachiel, traces/20261118-011447): the chained cast of 903
/// runs after every unit, when the two slimes' hatred is -1.9980 (uid 17)
/// and -1.9845 (uid 18). WeightedTarget<__Canon>.CompareTo
/// quantizes both to floor(w / 0.1) = 19 (HATRED gap, FilterUtil.Filter
///  /.cctor ), and the tie goes to Entity.CompareTo
/// : the lower uid 17, at (8.2386, 2.8729), not the nearer-to-exit 18.
#[test]
fn operator_hatred_ties_within_the_gap_go_to_the_lower_uid() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 141146590}},
        "squad": [{"charId": "char_211_adnach", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0, "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 61, "charId": "char_211_adnach", "row": 2, "col": 9, "direction": "LEFT"}], "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    while b.frame < 903 { b.tick(); }
    let u = (0..b.world.len()).find(|&u| b.world.unit_meta[u].id == "char_211_adnach").expect("adnach");
    let ft = b.world.native_facing[u].face_to;
    let device = (8.238599777f32 - 9.0, 2.872900009f32 - 2.0);
    assert!((ft.0 - device.0).abs() < 1e-3 && (ft.1 - device.1).abs() < 1e-3, "sim {ft:?} device {device:?}");
}

/// P3 ranged arts: a cast whose target escaped before the strike finishes
/// with reason 3 before any spell (ExecuteSpell -> DoOnHasNoTarget
///  -> FinishIfNot(3)), and Ability.UpdateCooldownWhenFinish
/// resets the cooldown (CheckAtPreCastPhase). PC c6-orchid
/// (20261117-191210, seed 119388818): the 1062 cast loses its slime (escape
/// 1064); the device leaves ATTACK at 1080 and, on the find-target ticker
/// phase that sets, starts the next attack at 1251 (projectile 1269).
#[test]
fn a_cast_without_target_at_the_strike_resets_the_cooldown() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 119388818}},
        "squad": [{"charId": "char_278_orchid", "evolvePhase": 0, "level": 30, "mainSkillLvl": 7, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 61, "charId": "char_278_orchid", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut changes = Vec::new();
    let mut prev = None;
    while b.frame < 1253 {
        b.tick();
        if b.frame < 1040 { continue; }
        let u = (0..b.world.len()).find(|&u| b.world.op[u].is_some()).unwrap();
        let st = b.world.op_state[u];
        if prev.is_some_and(|p| p != st) { changes.push((b.frame, st)); }
        prev = Some(st);
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    assert_eq!(changes, vec![(1080, 1), (1251, crate::systems::combat::OP_ATTACK)]);
}

/// An area attack with `_allowNoTarget` does not end at a strike without a
/// target: DoOnHasNoTarget (slot 85) runs FinishIfNot(3) only when
/// !get_allowNoTarget (slot 18), so there is no reason-3 cooldown reset.
/// PC c5-lava (20261117-111419, seed 90717427): the 573 cast's gopro leaves
/// at 593, the 598 strike hits nothing, the device stays in ATTACK until the
/// 2.9 s cooldown (661) and starts the next attack at 715 (hit 753).
#[test]
fn an_area_attack_allowing_no_target_keeps_its_cooldown() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 90717427}},
        "squad": [{"charId": "char_121_lava", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 541, "charId": "char_121_lava", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut changes = Vec::new();
    let mut prev = None;
    while b.frame < 716 {
        b.tick();
        if b.frame < 570 { continue; }
        let u = (0..b.world.len()).find(|&u| b.world.op[u].is_some()).unwrap();
        let st = b.world.op_state[u];
        if prev.is_some_and(|p| p != st) { changes.push((b.frame, st)); }
        prev = Some(st);
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    // Device states: deploy 7 -> idle 572, ATTACK 573, idle 661, ATTACK 715.
    assert_eq!(changes, vec![(572, 1), (573, crate::systems::combat::OP_ATTACK), (661, 1), (715, crate::systems::combat::OP_ATTACK)]);
}

/// Kroos S1 (ReplacementSkill + MultiRangedAttack, times 2, _triggerDelta
/// 0.05) replaces the next normal cast: the strike creates the first bolt
/// and the second follows once 0.05 s has passed. P3 trace
/// 20261117-110815 (c5 Kroos): normal bolts 515 545 575 728, skill_start
/// 744, MultiRangedAttack bolts 758 and 760.
#[test]
fn kroos_power_strike_shoots_two_bolts_from_the_next_cast() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 90352528}},
        "squad": [{"charId": "char_124_kroos", "evolvePhase": 0, "level": 30, "mainSkillLvl": 7, "skillIndex": 0, "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 61, "charId": "char_124_kroos", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let mut seen = std::collections::HashSet::new();
    let mut created = Vec::new();
    while b.frame < 770 {
        b.tick();
        for p in &b.projectiles {
            if seen.insert(p.id) { created.push(b.frame); }
        }
    }
    assert_eq!(created, vec![515, 545, 575, 728, 758, 760]);
}

/// Orchid's sluggish hits and the killing hit (PC c6-orchid
/// 20261117-191210, seed 119388818, S1 at 1441).
#[derive(Default)]
struct OrchidHits(Vec<(u32, &'static str, u32)>);
impl crate::event::Sink for OrchidHits {
    const ENABLED: bool = true;
    fn emit(&mut self, e: &crate::event::Event, _: &[String]) {
        let dst = e.dst.as_ref().map(|d| d.uid).unwrap_or(u32::MAX);
        match (&e.kind, &e.payload) {
            (crate::event::Kind::BuffAdd, crate::event::Payload::Buff(b)) if b.key == "sluggish" => self.0.push((e.frame, "add", dst)),
            (crate::event::Kind::BuffRemove, crate::event::Payload::Buff(b)) if b.key == "sluggish" => self.0.push((e.frame, "remove", dst)),
            (crate::event::Kind::DamageSettle, _) => self.0.push((e.frame, "damage", dst)),
            _ => {}
        }
    }
}


/// S1's attack-speed buff at 1441 lands 16 frames into a 1.9 s cooldown:
/// Entity.OnAttributeDirty -> OnAttackTimeChanged (RangedAttack
/// f6a750 -> AbstractAnimatedAbility f90d80, `_timeMode` 0) ->
/// PeriodicTimer.ResetButKeepProgress 1e4ae20 keeps the elapsed fraction of
/// the new 1.52 s period, so the next cast starts at 1475; its target leaves
/// range before the 1493 strike, the cooldown resets and the recast fires
/// at 1511. Device: sluggish + 325 damage at 1446 and 1515.
#[test]
fn an_attack_speed_change_keeps_the_cooldown_progress() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 119388818}},
        "squad": [{"charId": "char_278_orchid", "evolvePhase": 0, "level": 30, "mainSkillLvl": 7, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 61, "charId": "char_278_orchid", "row": 2, "col": 9, "direction": "LEFT"}],
        "skillScript": [{"tick": 1441, "charId": "char_278_orchid"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, OrchidHits::default(), false, BattleOpts::default()).unwrap();
    while b.frame < 1521 { b.tick(); }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let mut hits: Vec<_> = b.sink.0.iter().filter(|h| (1442..=1520).contains(&h.0) && h.1 != "remove").map(|h| (h.0, h.1)).collect();
    hits.sort();
    assert_eq!(hits, vec![(1446, "add"), (1446, "damage"), (1515, "add"), (1515, "damage")]);
}

/// Projectile.ActionController.OnHitTarget attaches the trait's
/// sluggish before the damage, so the killing hit at 1702 still adds it and
/// the death removes it in the same frame (device buff_start,
/// buff_mark_finish, entity_buff_finish, damage, all at 1702).
#[test]
fn a_killing_hit_still_attaches_the_slow_before_the_damage() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 119388818}},
        "squad": [{"charId": "char_278_orchid", "evolvePhase": 0, "level": 30, "mainSkillLvl": 7, "skillIndex": 0,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 61, "charId": "char_278_orchid", "row": 2, "col": 9, "direction": "LEFT"}],
        "skillScript": [{"tick": 1441, "charId": "char_278_orchid"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, OrchidHits::default(), false, BattleOpts::default()).unwrap();
    while b.frame < 1704 { b.tick(); }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let kill: Vec<_> = b.sink.0.iter().filter(|h| h.0 == 1702).copied().collect();
    let killed = kill.iter().find(|h| h.1 == "damage").expect("1702 hit").2;
    assert!(kill.iter().all(|h| h.2 == killed), "{kill:?}");
    assert_eq!(kill.first().map(|h| h.1), Some("add"), "{kill:?}");
    assert!(kill.iter().any(|h| h.1 == "remove"), "{kill:?}");
    assert!(!b.world.alive[killed as usize]);
}

/// An INPUT_TARGET area MeleeAttack (char_341_sntlla, CircleRange 1.1) casts
/// through the prefab clock and hits everything around the input target
/// (PC rule-spec AbilityStandard.UpdateTargets case 2). P3 c10-sntlla
/// (20261118-082220, seed 166799242, E0 30, deploy 631 at (2,9) LEFT):
/// ATTACK at 714, hit 730 on gopro#2; ATTACK at 840, hit 856 on both slimes.
#[test]
fn an_input_target_area_attack_hits_around_its_target_after_the_cast() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 166799242}},
        "squad": [{"charId": "char_341_sntlla", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": -1,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 631, "charId": "char_341_sntlla", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, OrchidHits::default(), false, BattleOpts::default()).unwrap();
    while b.frame < 860 { b.tick(); }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let mut hits: Vec<(u32, usize)> = Vec::new();
    for h in b.sink.0.iter().filter(|h| h.1 == "damage" && h.0 >= 700) {
        match hits.last_mut() { Some(l) if l.0 == h.0 => l.1 += 1, _ => hits.push((h.0, 1)) }
    }
    assert_eq!(hits, vec![(730, 1), (856, 2)]);
}

/// A chain caster (char_4004_pudd, trait attack@max_target 3) fires its
/// RangedAttack projectile; the ChainLightningHitBehaviour hits the chain at
/// the reach, x0.85 per jump. P3 c10-pudd (20261118-080339, seed 165678209,
/// E0 30, deploy 571 at (2,9) LEFT): hits 732 / 801 on gopro#1, 872 on two
/// slimes, 941 on two slimes and gopro#2.
#[test]
fn a_chain_attack_hits_the_chain_when_its_projectile_reaches() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 165678209}},
        "squad": [{"charId": "char_4004_pudd", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": -1,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 571, "charId": "char_4004_pudd", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, OrchidHits::default(), false, BattleOpts::default()).unwrap();
    while b.frame < 945 { b.tick(); }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let mut hits: Vec<(u32, usize)> = Vec::new();
    for h in b.sink.0.iter().filter(|h| h.1 == "damage" && h.0 >= 700) {
        match hits.last_mut() { Some(l) if l.0 == h.0 => l.1 += 1, _ => hits.push((h.0, 1)) }
    }
    assert_eq!(hits, vec![(732, 1), (801, 1), (872, 2), (941, 3)]);
}

#[derive(Default)]
struct BuffAndHits(Vec<(u32, &'static str, u32)>, &'static str);
impl crate::event::Sink for BuffAndHits {
    const ENABLED: bool = true;
    fn emit(&mut self, e: &crate::event::Event, _: &[String]) {
        let dst = e.dst.as_ref().map(|d| d.uid).unwrap_or(u32::MAX);
        match (&e.kind, &e.payload) {
            (crate::event::Kind::BuffAdd, crate::event::Payload::Buff(b)) if b.key == self.1 => self.0.push((e.frame, "buff", dst)),
            (crate::event::Kind::DamageSettle, _) => self.0.push((e.frame, "damage", dst)),
            _ => {}
        }
    }
}

/// P3 c10-ifrit (20261118-075711): the blastcaster's Default MeleeAttack
/// selects FROM_OWNER over its AutoLoadBoxRange (the attack range) and hits
/// every enemy in it after the cast (event 0.333 s): hits 725 / 901 x2 /
/// 989 x3 / 1263 / 1351 x2 / 1439 / 1527 / 1615 x2. The talent aura
/// ifrit_t_1 (AutoLoadBoxRange too) lands when an enemy's collider first
/// overlaps the range: 712, 840, 854, 953, 1249, 1274, 1471, 1566, 1616, 1629.
#[test]
fn a_blastcaster_hits_every_enemy_in_its_range_after_the_cast() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 165289310}},
        "squad": [{"charId": "char_134_ifrit", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": -1,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 661, "charId": "char_134_ifrit", "row": 3, "col": 6, "direction": "RIGHT"}],
        "maxTicks": 36000
    })).unwrap();
    let sink = BuffAndHits(Vec::new(), "ifrit_t_1");
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, sink, false, BattleOpts::default()).unwrap();
    while b.frame < 1640 { b.tick(); }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let mut hits: Vec<(u32, usize)> = Vec::new();
    for h in b.sink.0.iter().filter(|h| h.1 == "damage") {
        match hits.last_mut() { Some(l) if l.0 == h.0 => l.1 += 1, _ => hits.push((h.0, 1)) }
    }
    assert_eq!(hits, vec![(725, 1), (901, 2), (989, 3), (1263, 1), (1351, 2), (1439, 1), (1527, 1), (1615, 2)]);
    let buffs: Vec<u32> = b.sink.0.iter().filter(|h| h.1 == "buff").map(|h| h.0).collect();
    assert_eq!(buffs, vec![712, 840, 854, 953, 1249, 1274, 1471, 1566, 1616, 1629]);
}

/// P3 mystic (MultiChargeRangedAttack + AbilityChargeableGroup, see
/// mystic_charge.rs). Device trace 20261118-080945 (PC rule-spec, main_02-01,
/// seed 166044548, indigo E0 30, deploy 361 at (2,9) LEFT): charge actions
/// start at 393 / 484 / 575 (no target), so gopro#1 crosses the range
/// unattacked; full at 666; the 713 attack sends 1 + 3 projectiles at 739,
/// two hit gopro#2 at 741 (it dies); the 804 charge action stores one, the
/// 895 attack sends 1 + 1 projectiles that hit slime#1 at 922 and 923.
#[test]
fn a_mystic_stores_charges_without_a_target_and_releases_them_with_its_attack() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 166044548}},
        "squad": [{"charId": "char_469_indigo", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": -1,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 361, "charId": "char_469_indigo", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, OrchidHits::default(), false, BattleOpts::default()).unwrap();
    while b.frame < 930 { b.tick(); }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let mut hits: Vec<(u32, usize)> = Vec::new();
    for h in b.sink.0.iter().filter(|h| h.1 == "damage") {
        match hits.last_mut() { Some(l) if l.0 == h.0 => l.1 += 1, _ => hits.push((h.0, 1)) }
    }
    assert_eq!(hits, vec![(741, 2), (922, 1), (923, 1)]);
}

/// The mystic host leaves operators whose active talent feeds the charge
/// abilities on their literal talent hosts (mystic_charge::talent_fed): at
/// E2 iris (储存的攻击能量 134%), ebnhlz (135% + an elite-only ex charge) and
/// delphn (a Sarkaz-only ex charge); at E0 none of them is fed.
#[test]
fn mystic_talents_that_feed_the_charge_keep_their_literal_hosts() {
    for (id, phase, fed) in [("char_338_iris", 2, true), ("char_4046_ebnhlz", 2, true), ("char_4110_delphn", 2, true),
                             ("char_338_iris", 0, false), ("char_4046_ebnhlz", 0, false), ("char_4110_delphn", 0, false)] {
        let s: Snapshot = serde_json::from_value(json!({
            "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
            "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 1}},
            "squad": [{"charId": id, "evolvePhase": phase, "level": 1, "mainSkillLvl": 1, "skillIndex": -1, "potentialRank": 0, "favorPoint": 0}],
            "deployScript": [], "maxTicks": 10
        })).unwrap();
        let b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
        assert_eq!(crate::mystic_charge::talent_fed(&b.ops[0]), fed, "{id} E{phase}");
    }
}

fn p3_template(id: &str) -> Battle<NullSink> {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 1}},
        "squad": [{"charId": id, "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": -1, "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [], "maxTicks": 10
    })).unwrap();
    Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap()
}

/// A Default `_attack` of class MeleeAttack fires nothing (CreateProjectile
/// is RangedAttack f699c0 and its subclasses only), so lava2 / skfire, whose
/// first RangedAttack is a skill mode's, attack through their prefab area
/// like lava instead of the literal ArtsArea trait.
#[test]
fn a_melee_attack_area_caster_does_not_fire_a_skill_modes_projectile() {
    for id in ["char_1011_lava2", "char_166_skfire", "char_121_lava"] {
        let b = p3_template(id);
        let t = &b.ops[0];
        assert!(t.area_melee.is_some() && t.trait_combat.is_none() && t.attack_hits.is_none(), "{id}");
    }
}

/// halo / pasngr: the trait object's SkillInfluencedTalent writes the trait's
/// attack@ keys like Talent (GenerateAttackBlackboard 9ecff0 is not
/// overridden); halo's ChainedSelector reads them with the chain. prefix.
/// E0 trait: max_target 3.
#[test]
fn skill_influenced_trait_objects_feed_the_chain_max_target() {
    for id in ["char_135_halo", "char_472_pasngr", "char_4004_pudd"] {
        let b = p3_template(id);
        let ch = b.ops[0].attack_hits.as_ref().and_then(|h| h.chain.as_ref()).unwrap_or_else(|| panic!("{id} chain"));
        assert_eq!(ch.max_target, 3, "{id}");
    }
}

/// 12fce: CircleRange `_scaleble` 1 keeps its collider radius while the
/// options radius is negative (InitCollidersIfNot 9df490; UnitMode.OnInit
/// b128c0: no "range_scale" / "ability_range_radius", Unit.GetModeRangeRadius
/// b17200 = -1). dusk: MultiMeleeAttack with `_additionalTimes` 0 and no
/// "times" key casts one spell (CheckAnotherSpell f53330). Both attack
/// through their Default prefab area.
#[test]
fn scalable_circle_and_single_spell_multi_melee_casters_attack_through_their_area() {
    for id in ["char_009_12fce", "char_2015_dusk"] {
        let b = p3_template(id);
        let t = &b.ops[0];
        assert!(t.area_melee.is_some() && t.trait_combat.is_none(), "{id}: {:?} {:?}", crate::area_melee::default_attack(id).map(|a| a.is_some()), b.refused);
    }
}

#[derive(Default)]
struct BuffsAndDamage(Vec<(u32, String)>, Vec<(u32, i64)>);
impl crate::event::Sink for BuffsAndDamage {
    const ENABLED: bool = true;
    fn emit(&mut self, e: &crate::event::Event, _: &[String]) {
        match (&e.kind, &e.payload) {
            (crate::event::Kind::BuffAdd, crate::event::Payload::Buff(b)) if b.key.starts_with("cammou") => self.0.push((e.frame, b.key.to_string())),
            (crate::event::Kind::DamageSettle, crate::event::Payload::Damage(d)) => self.1.push((e.frame, (d.formula.to_f64() * 100.0).round() as i64)),
            _ => {}
        }
    }
}

/// Damage settles as (frame, target uid, final HP damage x 100).
#[derive(Default)]
struct DamageValues(Vec<(u32, u32, i64)>);
impl crate::event::Sink for DamageValues {
    const ENABLED: bool = true;
    fn emit(&mut self, e: &crate::event::Event, _: &[String]) {
        if let crate::event::Payload::Damage(d) = &e.payload {
            let dst = e.dst.as_ref().map(|d| d.uid).unwrap_or(u32::MAX);
            self.0.push((e.frame, dst, (d.hp_damage.as_f32() as f64 * 100.0).round() as i64));
        }
    }
}

/// P3 c10-cammou (20261118-081550): the trait buff cammou_tr casts
/// the Default mode's FunnelNormalAttack at every RangedAttack target one
/// frame after the main projectile (516 / 517, 555 / 556,...); the funnel
/// hits for ATK x 0.2 + 0.15 per repeat on the same target (29.6, 51.8 on
/// gopro; 37, 64.75 on a slime, back to 37 on a new target).
#[test]
fn a_funnel_follows_every_ranged_attack_with_the_trait_ramp() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 166408245}},
        "squad": [{"charId": "char_328_cammou", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": -1,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 271, "charId": "char_328_cammou", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, BuffsAndDamage::default(), false, BattleOpts::default()).unwrap();
    while b.frame < 1020 { b.tick(); }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    // Device: the trait buff starts at the deploy frame (Character.OnBorn
    // attaches the trait after inited), the Default UnitMode one on the
    // first Buff tick.
    assert_eq!(b.sink.0, vec![(271, "cammou_tr".to_string()), (272, "cammou_effect".to_string())]);
    // Main RangedAttack hits (ATK 148 / 185 after the target's DEF).
    let main: Vec<_> = b.sink.1.iter().filter(|h| h.1 == 14800 || h.1 == 18500).copied().collect();
    assert_eq!(main, vec![(519, 14800), (559, 14800), (732, 14800), (772, 14800), (862, 18500), (899, 18500), (939, 18500), (980, 18500), (1017, 18500)]);
    // Funnel hits: the CammouTrait ramp in device order (frame, value); the
    // first funnel's flight matches the device positions (518 (8.1571,
    // 2.8702), 519 (7.9847, 3.0862)).
    // Pending evidence: the device 556 / 937 / 976 funnels start elsewhere
    // than the Attack clip pose of F_Drone_3 and land at 558 / 938 / 979;
    // their frames are left out until the request in
    // P3 progress notes (cammou
    // funnel start) is answered; their values stay checked.
    let funnel: Vec<_> = b.sink.1.iter().filter(|h| h.1 != 14800 && h.1 != 18500).copied().collect();
    assert_eq!(funnel.iter().map(|h| h.1).collect::<Vec<_>>(), vec![2960, 5180, 2960, 5180, 3700, 6475, 3700, 3700, 3700]);
    let known: Vec<_> = funnel.iter().enumerate().filter(|(i, _)| ![1, 6, 7].contains(i)).map(|(_, h)| *h).collect();
    assert_eq!(known, vec![(520, 2960), (733, 2960), (772, 5180), (863, 3700), (900, 6475), (1017, 3700)]);
}

/// P3 veen (AbilitySelectableGroup over two MultiChargeRangedAttack slots
/// sharing a MergeableChargeRangeAttack; mystic_charge::merge_select).
/// Device trace 20261118-155751 (PC rule-spec, main_02-01, seed 194130262, veen
/// E0 30, deploy 481 at (2,9) LEFT): the base attack (search 513) hits
/// gopro#1 at 527 for 616.8; charges at 614 / 700 / 786 (ball merged at 786,
/// veen_t_1 toggles to atk +2% at 792, so the 861 attack comes 90 frames after
/// 771); the 861 attack is AttackWithMergeBall: one merged projectile (3 x
/// 786.42 = 2359.26) kills slime#1 at 875 before the merged_base shot lands.
#[test]
fn veen_merges_three_charges_into_one_projectile_at_three_times_the_attack() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 194130262}},
        "squad": [{"charId": "char_4226_veen", "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": -1,
                   "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 481, "charId": "char_4226_veen", "row": 2, "col": 9, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, DamageValues::default(), false, BattleOpts::default()).unwrap();
    while b.frame < 880 { b.tick(); }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let hits: Vec<(u32, i64)> = b.sink.0.iter().map(|h| (h.0, h.2)).collect();
    assert_eq!(hits, vec![(527, 61680), (875, 235926)]);
}

/// The 34 ranged arts area casters at E0 / level 30 (Default attack) and
/// the path each attacks through: "area" (prefab area MeleeAttack /
/// MultiMeleeAttack), "hits" (projectile hit behaviours), "mystic" (the
/// mystic charge host) or "literal" (the literal trait host or a refusal).
/// Progress counts an operator only on a hosted path (coordinator 11-18).
#[test]
fn area_caster_hosting_census() {
    let groups: [(&str, &[&str]); 5] = [
        ("splash", &["char_009_12fce", "char_121_lava", "char_109_fmout", "char_253_greyy", "char_166_skfire", "char_373_lionhd", "char_341_sntlla", "char_4031_liesel", "char_1011_lava2", "char_213_mostma", "char_2015_dusk", "char_4141_marcil"]),
        ("blast", &["char_4051_akkord", "char_489_serum", "char_446_aroma", "char_134_ifrit", "char_4229_aphris"]),
        ("chain", &["char_4004_pudd", "char_306_leizi", "char_135_halo", "char_472_pasngr"]),
        ("mystic", &["char_469_indigo", "char_338_iris", "char_297_hamoni", "char_4110_delphn", "char_4046_ebnhlz", "char_4226_veen"]),
        ("funnel", &["char_328_cammou", "char_4013_kjera", "char_4040_rockr", "char_4054_malist", "char_4236_tmslot", "char_377_gdglow", "char_1038_whitw2"]),
    ];
    let mut got = Vec::new();
    for (g, ids) in groups {
        for id in ids {
            let s: Snapshot = serde_json::from_value(json!({
                "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
                "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 1}},
                "squad": [{"charId": id, "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": -1, "potentialRank": 0, "favorPoint": 0}],
                "deployScript": [{"tick": 700, "charId": id, "row": 2, "col": 9, "direction": "LEFT"}], "maxTicks": 800
            })).unwrap();
            let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
            while b.frame < 705 { b.tick(); }
            assert_eq!(b.live_ops.len(), 1, "{id} deployed");
            let t = &b.ops[0];
            let path = if !b.refused.is_empty() { "literal" }
                // A7: a CammouTrait / MultiFunnelTrait owner casts its prefab
                // funnel (cammou_funnel::owns, systems/cammou_funnel.rs).
                else if g == "funnel" { if b.live_ops.first().is_some_and(|&u| b.cammou_hosted(u)) { "prefab" } else { "literal" } }
                else if g == "mystic" { if b.live_ops.first().is_some_and(|&u| b.mystic_slot(u).is_some()) { "mystic" } else { "literal" } }
                // Chain casters keep their Chain plan for the chain while the
                // projectile's hit behaviours carry the hits (74b9d3cfb).
                else if g == "chain" { if t.attack_hits.is_some() { "hits" } else { "literal" } }
                else if t.trait_combat.is_some() { "literal" }
                else if t.area_melee.is_some() { "area" }
                else if t.attack_hits.is_some() { "hits" }
                else { "literal" };
            if path != "literal" { got.push(format!("{g} {} {path}", id.rsplit('_').next().unwrap())); }
        }
    }
    // Not hosted: marcil (AbilitySelectableGroup), aphris (AphrisMeleeAttack
    // over AphrisRange, A7 pending), whitw2 (MultiFunnelsNormalAttack).
    assert_eq!(got, [
        "splash 12fce area", "splash lava area", "splash fmout area", "splash greyy hits", "splash skfire area",
        "splash lionhd area", "splash sntlla area", "splash liesel area", "splash lava2 area", "splash mostma area",
        "splash dusk area", "blast akkord area", "blast serum area", "blast aroma area", "blast ifrit area",
        "chain pudd hits", "chain leizi hits", "chain halo hits", "chain pasngr hits",
        "mystic indigo mystic", "mystic iris mystic", "mystic hamoni mystic", "mystic delphn mystic", "mystic ebnhlz mystic",
        "mystic veen mystic",
        "funnel cammou prefab", "funnel kjera prefab", "funnel rockr prefab", "funnel malist prefab", "funnel tmslot prefab", "funnel gdglow prefab",
    ]);
}

/// Which E0 ranged single healers heal through a hosted path (no refusal):
/// physician plain heal, healer FarHeal (near zone = trait buff range_id
/// 2-3), wandermedic ElementHeal. Watchmen: without a skill, a mode only a
/// skill enters is never entered, so kalts2 is hosted (its skill mode's
/// refusal does not apply); taraxa's refused mode is no skill's and still
/// refuses.
#[test]
fn ranged_single_healer_hosting_census() {
    let ids = ["char_285_medic2", "char_120_hibisc", "char_212_ansel", "char_117_myrrh", "char_187_ccheal", "char_298_susuro",
        "char_108_silent", "char_171_bldsk", "char_345_folnic", "char_4196_reckpr", "char_402_tuye", "char_147_shining", "char_003_kalts",
        "char_385_finlpp", "char_348_ceylon", "char_436_whispr", "char_4173_nowell", "char_4042_lumen",
        "char_4041_chnut", "char_473_mberry", "char_449_glider", "char_4114_harold", "char_1016_agoat2",
        "char_4222_taraxa", "char_1052_kalts2"];
    let mut got = Vec::new();
    for id in ids {
        let s: Snapshot = serde_json::from_value(json!({
            "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
            "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 1}},
            "squad": [{"charId": id, "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": -1, "potentialRank": 0, "favorPoint": 0}],
            "deployScript": [{"tick": 700, "charId": id, "row": 2, "col": 9, "direction": "LEFT"}], "maxTicks": 800
        })).unwrap();
        let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
        while b.frame < 705 { b.tick(); }
        assert_eq!(b.live_ops.len(), 1, "{id} deployed");
        let t = &b.ops[0];
        assert_eq!(t.damage_type, crate::data::DamageType::Heal, "{id}");
        let kind = t.support_trait.as_ref().map(|p| p.kind);
        if kind == Some(crate::trait_support::Kind::FarHeal) {
            assert_eq!(t.support_trait.as_ref().unwrap().jump_grids, crate::c10e_tests::data().unwrap().range_grids("2-3").unwrap(), "{id} near zone");
        }
        if b.refused.is_empty() { got.push(format!("{} {kind:?}", id.rsplit('_').next().unwrap())); }
    }
    assert_eq!(got, [
        "medic2 None", "hibisc None", "ansel None", "myrrh None", "ccheal None", "susuro None", "silent None", "bldsk None",
        "folnic None", "reckpr None", "tuye None", "shining None", "kalts None",
        "finlpp Some(FarHeal)", "ceylon Some(FarHeal)", "whispr Some(FarHeal)", "nowell Some(FarHeal)", "lumen Some(FarHeal)",
        "chnut Some(ElementHeal)", "mberry Some(ElementHeal)", "glider Some(ElementHeal)", "harold Some(ElementHeal)", "agoat2 Some(ElementHeal)",
        "kalts2 Some(Watchman)",
    ]);
}

/// Audit (11-18): deploy every operator listed in P3_AUDIT_OPS (lines
/// "<charId> M|R"; melee at (3,8), ranged at (2,9), LEFT, E0 30, no skill)
/// and print the refusals the simulator records for it. Diagnostic only.
#[test]
#[ignore]
fn audit_counted_operator_refusals() {
    let Ok(path) = std::env::var("P3_AUDIT_OPS") else { return };
    let text = std::fs::read_to_string(path).unwrap();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let mut it = line.split_whitespace();
        let id = it.next().unwrap();
        let (row, col) = if it.next() == Some("M") { (3, 8) } else { (2, 9) };
        let s: Snapshot = serde_json::from_value(json!({
            "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
            "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 1}},
            "squad": [{"charId": id, "evolvePhase": 0, "level": 30, "mainSkillLvl": 1, "skillIndex": -1, "potentialRank": 0, "favorPoint": 0}],
            "deployScript": [{"tick": 700, "charId": id, "row": row, "col": col, "direction": "LEFT"}], "maxTicks": 800
        })).unwrap();
        let r = std::panic::catch_unwind(|| {
            let mut b = match Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()) { Ok(b) => b, Err(e) => return (0, vec![format!("new_with: {e:?}")]) };
            while b.frame < 705 { b.tick(); }
            (b.live_ops.len(), b.refused.iter().map(|(m, e)| format!("{m:?}:{}", e.chars().take(110).collect::<String>())).collect::<Vec<_>>())
        });
        match r {
            Ok((live, refused)) => eprintln!("AUDIT {id} live={live} refused={}", serde_json::to_string(&refused).unwrap()),
            Err(_) => eprintln!("AUDIT {id} panic"),
        }
    }
}

/// Audit (11-19): for each "charId:skillId" in P3_NATIVE_SKILLS, print what
/// the native CastSkill + ActiveBuffAbility host (opskill::compile_comps)
/// says about the selected level 7 skill, bypassing the literal text plans.
/// Diagnostic only.
#[test]
#[ignore]
fn audit_native_skill_hosts() {
    let Ok(list) = std::env::var("P3_NATIVE_SKILLS") else { return };
    let d = crate::c10e_tests::data().unwrap();
    for item in list.split(',').filter(|s| !s.is_empty()) {
        let (cid, sid) = item.split_once(':').unwrap();
        let lv = &d.skill_table[sid]["levels"][6];
        let prefab_id = lv["prefabId"].as_str().unwrap_or(sid);
        eprintln!("NATIVE {sid} {}", crate::opskill::native_probe(Some(cid), prefab_id, lv));
    }
}

/// P3 (11-19): bpipe S3 switches into its MultiMeleeAttack mode on the
/// native host (MultiMeleeAttack over a MeleeAttack Default, event branch:
/// 2 additional spells, each on the next of the clip's 3 attack events);
/// A7: so does excu S2 now that its two-event ThreePart clip records the
/// later spell (attack_timing `three.spells`).
#[test]
fn multi_melee_skill_mode_compiles_on_the_native_host() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let probe = |cid: &str, sid: &str| {
        let lv = &d.skill_table[sid]["levels"][6];
        crate::opskill::native_probe(Some(cid), lv["prefabId"].as_str().unwrap_or(sid), lv)
    };
    let b = probe("char_222_bpipe", "skchr_bpipe_3");
    assert!(b.starts_with("OK mode=Some((") && b.contains("\"S3\""), "{b}");
    let e = probe("char_279_excu", "skchr_excu_2");
    assert!(e.starts_with("OK mode=Some((") && e.contains("\"S2\""), "{e}");
}

/// P3 (11-19): saga S3 compiles on the native host: its mode attack's
/// `_activeBuffs` `saga_s_3[hit]` (ON_BUFF_START FilterByTargetHpRatio LT
/// hp_ratio -> AdvancedApplyDamage) is bound to the attack blackboard
/// (`attack@hp_ratio` 0.5) as a hit buff.
#[test]
fn saga_s3_mode_attack_hit_buff_binds_the_attack_blackboard() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let lv = &d.skill_table["skchr_saga_3"]["levels"][6];
    let plan = crate::opskill::compile(Some("char_362_saga"), lv["prefabId"].as_str().unwrap(), lv)
        .expect("prefab shape")
        .expect("saga S3 compiles natively");
    assert_eq!(plan.mode.as_ref().map(|m| m.1.as_str()), Some("S3"));
    assert_eq!(plan.hit_buffs.iter().map(|b| b.key.as_str()).collect::<Vec<_>>(), ["saga_s_3[hit]"]);
    assert!(plan.hit_buffs[0].graph.is_some());
    assert!(plan.recover_sp_when_affecting.is_some());
    // `value` (20) only renders the description: a display key.
    assert_eq!(plan.display_keys, ["value"]);
}

/// P3 (11-19): the native host refuses talent@ keys it does not host (the
/// talent blackboard override; B1 s4 shwaz S3 talent@prob: compiled, then
/// refused in data.rs, never cast).
#[test]
fn native_host_refuses_talent_keys_without_a_taker() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let lv = &d.skill_table["skchr_shwaz_3"]["levels"][6];
    let r = crate::opskill::native_probe(Some("char_340_shwaz"), lv["prefabId"].as_str().unwrap(), lv);
    assert!(r.starts_with("ERR talent@ keys talent@prob: talent blackboard override"), "{r}");
}

/// P3 (11-19) audit: every operator skill level the native host compiles
/// while letting a display-only blackboard key through (opskill.rs
/// display_keys): `DISPLAY <charId> <skillId> <level> <keys>`.
#[test]
#[ignore]
fn audit_display_only_keys() {
    let d = crate::c10e_tests::data().unwrap();
    for (cid, c) in d.character_table.as_object().unwrap() {
        for s in c["skills"].as_array().into_iter().flatten() {
            let Some(sid) = s["skillId"].as_str() else { continue };
            for (li, lv) in d.skill_table[sid]["levels"].as_array().into_iter().flatten().enumerate() {
                let prefab_id = lv["prefabId"].as_str().unwrap_or(sid);
                if let Some(keys) = crate::opskill::native_display_keys(Some(cid), prefab_id, lv).filter(|k| !k.is_empty()) {
                    eprintln!("DISPLAY {cid} {sid} {li} {}", keys.join(","));
                }
            }
        }
    }
}

/// P3 (11-19): a key shown in the description is not a display value by
/// itself: franka S2 `talent_scale` (read by name by the talent) still
/// refuses the native host; only the DISPLAY_KEYS evidence table lets one
/// through (saga S3 `value`).
#[test]
fn description_placeholders_are_not_display_values_by_themselves() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let lv = &d.skill_table["skchr_franka_2"]["levels"][6];
    let r = crate::opskill::native_probe(Some("char_106_franka"), lv["prefabId"].as_str().unwrap(), lv);
    assert!(r.starts_with("ERR blackboard talent_scale read by no compiled object"), "{r}");
}

/// P3 (11-19): the ProcAttack talents whose buff template rolls on
/// ON_CALCULATE_DAMAGE (bpipe_t_1, waaifu_t_1, critical_stun) roll on every
/// damage calculation, the later MultiMeleeAttack spells too (B1 s4 PC
/// rule-spec: bpipe S3 2478 / 2481 both procs); kroos2's talent buff is
/// `empty`, its roll is not this template's.
#[test]
fn proc_attack_talents_that_roll_on_calculate_damage_roll_per_spell() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let plan = |cid: &str| {
        let cand = d.character_table[cid]["talents"][0]["candidates"].as_array().unwrap().last().unwrap().clone();
        let key = cand["prefabKey"].as_str().unwrap_or("1").to_string();
        crate::talent_small_c::compile(&cand, crate::opcomp::talent_objects(&cand, cid, &key)).expect("small-C talent")
    };
    for cid in ["char_222_bpipe", "char_243_waaifu", "char_196_sunbr"] {
        let p = plan(cid);
        assert_eq!(p.kind, crate::talent_small_c::Kind::ProcAttack, "{cid}");
        assert!(p.per_damage_calc, "{cid}");
    }
    assert!(!plan("char_1021_kroos2").per_damage_calc);
}

/// P3 (11-19) extraction helper: `P3_EXTRACT_OUT=<path>` writes the
/// `cast_skills` and `templates` of `opcomp::extract` over the bindings
/// (data/operator_prefabs.json is updated add-only from it).
#[test]
#[ignore]
fn extract_cast_skills() {
    let Ok(out) = std::env::var("P3_EXTRACT_OUT") else { return };
    // the main checkout (the worktree has no references / bindings)
    let root = std::path::PathBuf::from(std::env::var("P3_EXTRACT_ROOT").unwrap_or_else(|_| ".".into()));
    let v = crate::opcomp::extract(
        &std::env::var_os("AK_BINDINGS_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| root.join("bindings")),
        &root.join("references/ArknightsGameData-battle/zh_CN/gamedata/battle/buff_template_data.json"),
    )
    .expect("extract");
    let keep = serde_json::json!({"cast_skills": v["cast_skills"], "templates": v["templates"], "skills_count": v["skills"].as_object().map(|o| o.len())});
    std::fs::write(out, serde_json::to_string(&keep).unwrap()).unwrap();
}

/// P3 (11-19) texas S2 prefab (skchr_texas_2, bindings rule-spec): CastSkill +
/// MultiRangedAttack (`_preDelay` 0.5, sword rain, stun) + BuffToOwner
/// charge_cost on `_runActionOnEvent` 4 (ON_SPELL_ON, once).
#[test]
fn texas_s2_cast_skill_prefab_is_extracted() {
    let comps = &crate::opcomp::data().cast_skills["skchr_texas_2"];
    let of = |class: &str| comps.iter().find(|c| c.class == class).unwrap_or_else(|| panic!("{class}"));
    let n = |c: &crate::prefab::Comp, k: &str| c.opts[k].as_f64().unwrap();
    let attack = of("MultiRangedAttack");
    assert_eq!(n(attack, "_preDelay"), 0.5);
    assert_eq!(n(attack, "_allowNoTarget"), 1.0);
    assert_eq!(attack.opts["_projectileKey"], "projectile_sword_rain");
    assert_eq!(attack.buffs["_activeBuffs"][0].key, "stun");
    let owner = of("BuffToOwner");
    assert_eq!(n(owner, "_runActionOnEvent"), 4.0);
    assert_eq!(n(owner, "_onlyRunOnce"), 1.0);
    assert_eq!(owner.buffs["_buffs"][0].key, "charge_cost");
    assert_eq!(n(of("CastSkill"), "_allowNoTarget"), 1.0);
    // skills whose logic is CastSkill + one attack ability (+ selector,
    // + BuffToOwner); vulpis S2 is the s5 first mismatch.
    let ids: Vec<&str> = crate::opcomp::data().cast_skills.keys().map(String::as_str).collect();
    assert_eq!(ids, ["skchr_acpion_1", "skchr_bibeak_2", "skchr_cqbw_1", "skchr_cqbw_3", "skchr_flamtl_2", "skchr_iris_2", "skchr_moeshd_2", "skchr_savage_2", "skchr_sqrrel_2", "skchr_texas_2", "skchr_vulpis_2", "sktok_archook", "sktok_supctl_1"]);
}

/// P3 (11-19, s6 742) thorns poison: enemy_1093_ccsbr (applyWay 1, melee)
/// takes damage[normal] 125 on device (112.5 after 10% resistance), not
/// damage[ranged] 250. RANGED 2 and ALL 3 take the ranged value.
#[test]
fn thorns_poison_ranged_check_uses_the_ranged_apply_way_bit() {
    use crate::talent_misc::checks_ranged_apply_way as ranged;
    assert!(!ranged(1));
    assert!(!ranged(0));
    assert!(ranged(2));
    assert!(ranged(3));
}

/// P3 (11-19, s1 754) saga S3 「同时攻击阻挡的所有敌人」: the S3 mode
/// attack selector is BlockedOrAdvancedSelectorWithRestPostSort
/// (`_limitTargetNum` 0, `_limitedMaxTargetNumToBlockedCnt` 1); the subclass
/// only overrides OnPostFilter. Device 754: one S3 hit lands on
/// nsabr#1 and nsabr#2 (both blocked) on the same frame.
#[test]
fn saga_s3_mode_hits_every_blocked_enemy() {
    let m = crate::opprefab::modes("char_362_saga").unwrap();
    assert_eq!(m["S3"].selector, "BlockedOrAdvancedSelectorWithRestPostSort");
    assert!(m["S3"].all_blocked());
    assert!(!m["Default"].all_blocked());
    assert!(m["Default"].single());
}

/// P3 (11-19, s1 754) saga talent 1 (literal Dying host): a lethal hit
/// leaves the enemy at 1 HP crippled; saga's later damage on it keeps its
/// value (saga_t_1 ON_OUTPUT_DAMAGE DAMAGE_IS_UNDEADABLE_THIS_TIME) and the
/// enemy stays at 1 HP. Device 754: nsabr#1 takes the S3 extra hit
/// (960, realDelta -161.56, cripple) then the main hit (960, realDelta 0).
#[test]
fn saga_damage_on_a_crippled_enemy_keeps_it_at_one_hp() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 54768869}},
        "squad": [{"charId": "char_362_saga", "evolvePhase": 2, "level": 1, "mainSkillLvl": 7, "skillIndex": 2, "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 31, "charId": "char_362_saga", "row": 3, "col": 8, "direction": "LEFT"}], "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let find = |b: &Battle<NullSink>| {
        let saga = (0..b.world.len()).find(|&u| b.world.alive[u] && b.world.unit_meta[u].id == "char_362_saga")?;
        let e = (0..b.world.len()).find(|&u| b.world.enemy[u].is_some() && b.world.alive[u])?;
        Some((saga as crate::world::Uid, e as crate::world::Uid))
    };
    while find(&b).is_none() && b.frame < 3000 { b.tick(); }
    let (saga, e) = find(&b).expect("saga deployed and an enemy alive");
    b.world.hp[e as usize] = crate::fp::Fp::from_data(100.0);
    b.deal_buff_damage(saga, e, crate::fp::Fp::from_data(960.0), crate::data::DamageType::True);
    assert_eq!(b.world.hp[e as usize], crate::fp::Fp::ONE);
    assert!(b.world.alive[e as usize]);
    b.deal_buff_damage(saga, e, crate::fp::Fp::from_data(960.0), crate::data::DamageType::True);
    assert_eq!(b.world.hp[e as usize], crate::fp::Fp::ONE);
    assert!(b.world.alive[e as usize]);
}

/// P3 (11-19, s1 768) a player command starts the skill begin coroutine in
/// PlayerOperationQueue.Drain before CoroutineSimulator.SimulateTick, and
/// StartCoroutine runs its first MoveNext at once: saga S3
/// (Skill_3_Begin 0.1333 s = 4 frames) commanded on 639 starts (SP spent) on
/// 642 on device (B1 s1, trace 20261118-231941), not 643.
#[test]
fn manual_skill_begin_wait_counts_from_the_command_frame() {
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 54768869}},
        "squad": [{"charId": "char_362_saga", "evolvePhase": 2, "level": 1, "mainSkillLvl": 7, "skillIndex": 2, "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [{"tick": 31, "charId": "char_362_saga", "row": 3, "col": 8, "direction": "LEFT"}],
        "skillScript": [{"tick": 900, "charId": "char_362_saga"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, NullSink, false, BattleOpts::default()).unwrap();
    let saga = |b: &Battle<NullSink>| (0..b.world.len()).find(|&u| b.world.alive[u] && b.world.unit_meta[u].id == "char_362_saga").map(|u| u as crate::world::Uid);
    let mut spent = None;
    while b.frame < 960 && spent.is_none() {
        if b.frame + 1 == 900 {
            let u = saga(&b).expect("saga deployed");
            let mut st = b.skill_state(u).unwrap();
            st.sp = crate::fp::Fp::from_int(1000);
            b.set_skill_state(u, st);
        }
        let before = saga(&b).and_then(|u| b.skill_state(u)).map(|s| s.sp);
        b.tick();
        let after = saga(&b).and_then(|u| b.skill_state(u)).map(|s| s.sp);
        if b.frame >= 900 && matches!((before, after), (Some(x), Some(y)) if y < x) { spent = Some(b.frame); }
    }
    assert_eq!(spent, Some(903), "4-frame begin clip, counted from the command frame");
}

/// P3 (11-19, s1 784) cripple ON_OWNER_KILLED_BY_MAIN_TARGET runs ModifySp on
/// the killer with the buff source as m_source: device B1 s1 (trace
/// 20261118-231941) frame 784, svrash kills the crippled nsabr#1 and gets
/// SP +2 whose source is char_362_saga.
#[test]
fn crippled_enemy_killed_gives_the_killer_sp_from_saga() {
    #[derive(Default)]
    struct Ev(Vec<crate::event::Event>);
    impl crate::event::Sink for Ev {
        const ENABLED: bool = true;
        fn emit(&mut self, e: &crate::event::Event, _: &[String]) { self.0.push(e.clone()); }
    }
    let s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "main_02-01", "levelId": "Obt/Main/level_main_02-01",
        "difficulty": "NORMAL", "roguelikeInput": {"hp": 8, "maxHp": 8, "meta": {"seed": 54768869}},
        "squad": [
            {"charId": "char_362_saga", "evolvePhase": 2, "level": 1, "mainSkillLvl": 7, "skillIndex": 2, "potentialRank": 0, "favorPoint": 0},
            {"charId": "char_172_svrash", "evolvePhase": 2, "level": 1, "mainSkillLvl": 7, "skillIndex": 2, "potentialRank": 0, "favorPoint": 0}],
        "deployScript": [
            {"tick": 31, "charId": "char_362_saga", "row": 3, "col": 8, "direction": "LEFT"},
            {"tick": 32, "charId": "char_172_svrash", "row": 3, "col": 7, "direction": "LEFT"}],
        "maxTicks": 36000
    })).unwrap();
    let mut b = Battle::new_with(crate::c10e_tests::data().unwrap(), &s, Ev::default(), false, BattleOpts::default()).unwrap();
    let id = |b: &Battle<Ev>, c: &str| (0..b.world.len()).find(|&u| b.world.alive[u] && b.world.unit_meta[u].id == c).map(|u| u as crate::world::Uid);
    let find = |b: &Battle<Ev>| {
        let e = (0..b.world.len()).find(|&u| b.world.enemy[u].is_some() && b.world.alive[u])?;
        Some((id(b, "char_362_saga")?, id(b, "char_172_svrash")?, e as crate::world::Uid))
    };
    while find(&b).is_none() && b.frame < 3000 { b.tick(); }
    let (saga, svrash, e) = find(&b).expect("saga and svrash deployed and an enemy alive");
    b.world.hp[e as usize] = crate::fp::Fp::from_data(100.0);
    b.deal_buff_damage(saga, e, crate::fp::Fp::from_data(960.0), crate::data::DamageType::True);
    assert_eq!(b.world.hp[e as usize], crate::fp::Fp::ONE, "crippled at 1 HP");
    b.sink.0.clear();
    b.deal_buff_damage(svrash, e, crate::fp::Fp::from_data(960.0), crate::data::DamageType::True);
    assert!(!b.world.alive[e as usize], "svrash kills the crippled enemy");
    let sp: Vec<_> = b.sink.0.iter().filter(|x| x.kind == crate::event::Kind::SpChange && x.dst.is_some_and(|d| d.uid == svrash)).collect();
    assert_eq!(sp.len(), 1, "one SP modifier on the killer");
    assert_eq!(sp[0].src.map(|r| r.uid), Some(saga), "m_source is saga");
    let crate::event::Payload::Raw { logic, .. } = &sp[0].payload else { panic!("raw sp_change") };
    assert_eq!(logic["value"].as_f64(), Some(2.0));
}
