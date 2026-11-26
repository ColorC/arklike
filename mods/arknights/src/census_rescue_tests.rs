//! C33: operators x skills the census (tests/operator_census.rs) refused,
//! rescued class by class. Each case builds a field with the operator
//! carrying the skill (E2 max level, skill level 7), casts it, and checks
//! the battle has no refusal and the skill started.
use crate::c10o_tests::{data, events, field, top};

/// Deploy `id` with skill `skill_index`, cast it, run `frames`; returns the
/// battle and the operator for case-specific checks.
fn cast(id: &str, skill_index: usize, frames: u32) -> (crate::c10o_tests::B, crate::world::Uid) {
    let d = data().expect("local gamedata");
    let mut sc = top(d, id, skill_index);
    sc.main_skill_lvl = 7;
    let (mut b, u) = field(d, sc, 0);
    assert!(b.refused.is_empty(), "{id} S{}: {:?}", skill_index + 1, b.refused);
    let mut s = b.skill_state(u).unwrap();
    s.sp = b.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;
    b.set_skill_state(u, s);
    if !b.cast_skill(u, "manual") {
        assert!(b.cast_skill(u, "auto"), "{id} S{}: cast {:?}", skill_index + 1, b.refused);
    }
    for _ in 0..frames {
        b.tick();
    }
    assert!(b.refused.is_empty(), "{id} S{}: {:?}", skill_index + 1, b.refused);
    assert!(
        events(&b).iter().any(|e| e["kind"] == "skill_start" && e["src"]["uid"] == u),
        "{id} S{}: no skill_start",
        skill_index + 1
    );
    (b, u)
}

/// Compile-time refusals of `id` with skill `skill_index` (census view).
fn refusals(id: &str, skill_index: usize) -> Vec<String> {
    let d = data().expect("local gamedata");
    let mut sc = top(d, id, skill_index);
    sc.main_skill_lvl = 7;
    d.operator(&sc).expect("template").refusals.iter().map(|(_, r)| r.clone()).collect()
}

/// ActiveBuff root Buffs with blackboard attribute modifiers whose effects
/// the literal route owns (skill_root_inputs.rs): the root key is live on
/// the operator once while the skill runs, either as the literal carrier's
/// identity (single BuffData) or as an identity-only Buff. Counterexamples:
/// a root whose template is a skill-specific body, or whose skill is not on
/// the literal route, stays refused.
#[test]
fn attribute_bearing_root_buffs_keep_their_identity() {
    if data().is_none() {
        return;
    }
    for (id, skill, root) in [
        ("char_369_bena", 0, "bena_s_1"),
        ("char_322_lmlee", 0, "lmlee_s_1"),
        ("char_4226_veen", 0, "veen_s_1_switch_mode"),
        ("char_4226_veen", 1, "veen_s_2_switch_mode"),
        ("char_1021_kroos2", 1, "kroos2_s_2[switch_mode]"),
    ] {
        let (b, u) = cast(id, skill, 20);
        let op = b.world.op[u as usize].as_ref().unwrap();
        let live: Vec<_> = op.skill_buffs.iter().map(|&x| b.buffs.spec_of(x).key.clone()).collect();
        assert_eq!(live.iter().filter(|k| *k == root).count(), 1, "{id}: one root Buff {root} in {live:?}");
    }
    for (id, skill, root) in [
        ("char_369_bena", 1, "bena_s_2"),
        ("char_4039_horn", 2, "horn_s_3[switch_mode]"),
        ("char_402_tuye", 1, "tuye_s_2[search_target_heal]"),
        ("char_4226_veen", 2, "veen_s_3_switch_mode"),
    ] {
        let want = format!("ActiveBuff early root {root}: attribute ownership Host pending");
        assert!(refusals(id, skill).iter().any(|r| r.contains(&want)), "{id}: {root} stays refused");
    }
}

/// C34 闪击: talent default mode T1 attacks through
/// BlockedAndAdvancedSelectorWithRestPostSort (prior flag STUNNED). Both
/// skills cast; of two blocked enemies the stunned one is the target;
/// operators whose default mode keeps the Default selector get no prior.
#[test]
fn rest_post_sort_selector_prefers_the_prior_flag() {
    let Some(d) = data() else { return };
    for skill in [0, 1] {
        cast("char_457_blitz", skill, 20);
    }
    let mut sc = top(d, "char_457_blitz", 0);
    sc.main_skill_lvl = 7;
    assert_eq!(d.operator(&sc).unwrap().default_prior_abnormal, Some(crate::buff::ABN_STUNNED));
    for id in ["char_362_saga", "char_271_spikes", "char_123_fang"] {
        assert_eq!(d.operator(&top(d, id, 0)).unwrap().default_prior_abnormal, None, "{id}");
    }
    let (mut b, u) = field(d, sc, 2);
    let es: Vec<_> = b.live_enemies.iter().copied().take(2).collect();
    for stunned in [0, 1] {
        for (i, &e) in es.iter().enumerate() {
            b.world.blocked_by[e as usize] = Some(u);
            b.world.block_seq[e as usize] = i as u32;
            b.world.abnormal[e as usize] &= !crate::buff::ABN_STUNNED;
        }
        b.world.abnormal[es[stunned] as usize] |= crate::buff::ABN_STUNNED;
        let (t, _, _, blocked) = b.select_operator_target(u).expect("target");
        assert!(blocked);
        assert_eq!(t, es[stunned], "stunned blocked enemy first");
    }
}

/// C36 白夜 unit rules: fan buff rows carry TARGET_FREE (the enemy leaves
/// operator selection) and DISARMED (the operator's attack stops); the
/// vanilla buff_table reader still runs STUNNED only.
#[test]
fn fan_rows_carry_target_free_and_disarmed() {
    let Some(d) = data() else { return };
    // The levels line's rows (limbus/web 0b737b29b unit_rules.json).
    let row = |key: &str, flag: &str| {
        let mut v: serde_json::Value = serde_json::from_str(r#"{"attributes": {"abnormalFlags": [], "abnormalImmunes": [], "abnormalAntis": [], "abnormalCombos": [], "abnormalComboImmunes": [], "attributeModifiers": []}, "buffKey": "", "loadFromDB": false, "isDurableBuff": false, "isDamageMissable": false, "isSilenceable": false, "isStunnable": false, "isFreezable": false, "isLevitatable": false, "isGroundBoundable": false, "statusResistable": -254, "templateKey": "empty", "disableOverride": false, "overrideKey": null, "overrideType": 0, "maxStackCnt": 1, "refreshRemainingTimeWhenStackMax": false, "clearAllStackCntWhenTimeUp": false, "maxValidStackCnt": -1, "independentCharacterSource": false, "overrideEffectKey": null, "overrideOnEventPriority": false, "onEventPriority": 0, "audioSignal": null, "lifeTimeType": -2147483646, "takeSnapshotWhenExtend": false, "durationKey": null, "remainingTimeKey": null, "lifeTime": 0.0, "triggerLifeType": 0, "triggerCnt": 0, "triggerInterval": -1.0, "waitFirstTriggerInterval": true, "firstTriggerInterval": -1.0, "priority": -1, "priorityBBKeys": [], "stripBlackboardParamsWithBuffKey": false, "blackboard": [], "enableInitDirectionFromSource": false}"#).unwrap();
        v["buffKey"] = key.into();
        v["attributes"]["abnormalFlags"] = serde_json::json!([flag]);
        v
    };
    let kind = crate::buff::SourceKind::Tile;
    assert!(crate::buff::spec_from_buff_table(&row("x", "TARGET_FREE"), None, kind).is_err());
    let (mut b, u) = field(d, top(d, "char_124_kroos", 0), 1);
    let mut t = None;
    for _ in 0..3000 {
        t = b.select_operator_target(u).map(|x| x.0);
        if t.is_some() { break; }
        b.tick();
    }
    let t = t.expect("an enemy in range");
    let shell = b.fan_row_spec(&row("lmb_wn_shell", "TARGET_FREE"), None, kind, true).expect("TARGET_FREE row");
    assert_ne!(shell.abnormal & crate::buff::ABN_TARGET_FREE, 0);
    let shell = b.buffs.register(shell);
    b.add_buff(shell, t, None);
    assert_ne!(b.world.abnormal[t as usize] & crate::buff::ABN_TARGET_FREE, 0);
    assert_ne!(b.select_operator_target(u).map(|x| x.0), Some(t), "target-free enemy is not selected");
    let disarm = b.fan_row_spec(&row("lmb_rule_disarmed", "DISARMED"), None, kind, true).expect("DISARMED row");
    let disarm = b.buffs.register(disarm);
    b.add_buff(disarm, u, None);
    assert_ne!(b.world.abnormal[u as usize] & crate::buff::ABN_DISARMED, 0);
    assert!(b.refused.is_empty(), "{:?}", b.refused);
}

/// C39 acc046 `atk_up_when_atk_in_ammo_skill_state`: ON_BUFF_START keeps
/// the buff only when the owner's skill is an ammo skill
/// (CheckTargetSkillDurationType AMMO -> IfNot -> FinishBuff).
#[test]
fn relic_row_checks_the_owner_skill_duration_type() {
    let Some(d) = data() else { return };
    let module: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(crate::repo_root().join("content/limbus/module.json")).unwrap()).unwrap();
    let rows = module["operatorBuffs"]["rogue_limbus_relic_acc046"].as_array()
        .or_else(|| module["operatorBuffsWaiting"]["rogue_limbus_relic_acc046"].as_array()).expect("acc046 rows").clone();
    assert_eq!(rows[0]["templateKey"], "atk_up_when_atk_in_ammo_skill_state");
    let kind = crate::buff::SourceKind::Tile;
    // toddi S2 is an ammo skill (durationType 1), kroos S1 is not.
    for (id, skill, kept) in [("char_363_toddi", 1, true), ("char_124_kroos", 0, false)] {
        let (mut b, u) = field(d, top(d, id, skill), 1);
        let spec = b.fan_row_spec(&rows[0], None, kind, true).expect("acc046 row");
        let spec = b.buffs.register(spec);
        let inst = b.add_buff(spec, u, None);
        b.tick();
        let dt = b.skill_state(u).and_then(|s| b.ops[s.def as usize].skill.as_ref().map(|k| k.duration_type));
        let alive = inst.is_some_and(|i| !b.buffs.insts[i as usize].finished);
        assert_eq!(alive, kept, "{id}: instance {inst:?}, skill durationType {dt:?}");
        assert!(b.refused.is_empty(), "{id}: {:?}", b.refused);
    }
}

/// kalts2 S2's talent aura row (kalts2_t_2[s2], ON_BUFF_LATE_ENABLE) opens
/// with FilterCharacterEvolvePhase. S2 runs on the ammo text
/// route, which does not enter mode 4, so the S2TalentAura slot stays
/// detached; the row repeats talent 2 (E2: an ally entering the range gets a
/// shield and hp recovery, no second copy while kalts2_t_2 from the same
/// source is held), and the literal talent host (talent_aura.rs EntryRegen)
/// already runs talent 2 on the current range. Observed: with S2 active an
/// ally in range gets the regen buff (hp recovery up) and the shield at E2,
/// nothing at E1.
#[test]
fn kalts2_s2_aura_filters_the_source_evolve_phase() {
    use crate::attributes::Attr;
    let Some(d) = data() else { return };
    assert!(refusals("char_1052_kalts2", 1).is_empty(), "{:?}", refusals("char_1052_kalts2", 1));
    for phase in [2usize, 1] {
        let mut k = top(d, "char_1052_kalts2", 1);
        k.main_skill_lvl = 7;
        if phase == 1 {
            k.evolve_phase = 1;
            k.level = 80;
        }
        let (mut b, us) = crate::c10o_tests::field_squad(d, vec![k, top(d, "char_124_kroos", 0)], 0);
        let (u, ally) = (us[0], us[1]);
        let mut s = b.skill_state(u).unwrap();
        s.sp = b.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;
        b.set_skill_state(u, s);
        assert!(b.cast_skill(u, "manual") || b.cast_skill(u, "auto"), "E{phase} cast {:?}", b.refused);
        let (mut regen, mut shield, mut on) = (false, false, false);
        for _ in 0..120 {
            b.tick();
            if !b.skill_state(u).is_some_and(|s| s.active.is_some()) {
                continue;
            }
            on = true;
            regen |= b.buffs.insts.iter().any(|i| !i.finished && i.owner == ally && b.buffs.specs[i.spec as usize].key == "aura_entry_regen")
                && b.world.attrs[ally as usize].get(Attr::HpRecoveryPerSec) > crate::fp::Fp::ZERO;
            shield |= b.aura_talent_runtime.shield(ally) > 0;
        }
        assert!(on, "E{phase}: S2 never active");
        assert!(b.refused.is_empty(), "E{phase}: {:?}", b.refused);
        assert_eq!((regen, shield), (phase == 2, phase == 2), "E{phase}: regen / shield on the ally");
    }
}

/// C33 effects (team lead 11-23: compiling is not enough; a talent on the same attribute is separated by a
/// control, not assumed): each rescued pair, at E2 and at E1 max level, skill level 7, on RO1 1-1 with
/// enemies on the field. The skill run records the frames the skill is active; the control run (same
/// field, skill not cast) measures the same frames. Skill minus control is the skill-level-7 blackboard:
/// bena S1 atk +0.8 / max hp -0.5 of the raw value, lmlee S1 atk +0.4 raw, veen S1 attack speed +75,
/// veen S2 base attack time -0.5 and k stacks of attack speed +7 / atk +0.11 raw (the same k), kroos2 S2
/// base attack time -0.3 and 2 shots per attack (more than twice the control's hit rate; the 4-shot
/// phase after 40 hits is not checked). No skill holds its unit in the SkillState while it is active
/// (C59: a `switch_mode_restart_fsm` root kept kroos2 S2 / veen S1 / veen S2 there for the whole
/// duration, without attacking). Veen S2's stacks are asserted apart (`c33_veen_s2_stacks`, ignored:
/// a known gap).
#[test]
fn c33_rescued_skills_show_their_blackboard() {
    c33_cases(&[("char_369_bena", 0, 70), ("char_322_lmlee", 0, 80), ("char_4226_veen", 0, 80), ("char_4226_veen", 1, 80), ("char_1021_kroos2", 1, 70)], false);
}

/// Known gap (line C, C59): veen S2 attacks with base attack time -0.5 but no stack of attack speed +7 /
/// atk +0.11 ever appears (the stacking lives in her skill mode's abilities, which the literal route does
/// not run). Ignored until it does; it asserts the stacks.
#[test]
#[ignore = "known gap: veen S2 stacks never appear (line C C59)"]
fn c33_veen_s2_stacks() {
    c33_cases(&[("char_4226_veen", 1, 80)], true);
}

fn c33_cases(cases: &[(&'static str, usize, i64)], stacks: bool) {
    use crate::attributes::Attr;
    let Some(d) = data() else { return };
    #[derive(Debug, Default, Clone, Copy)]
    struct Obs { atk: f64, hp: f64, aspd: f64, bat: f64, attacks: usize, hits: usize, target_frames: usize, skill_state_frames: usize, hit_frames: usize }
    let near = |a: f64, b: f64| (a - b).abs() <= 0.005 * b.abs().max(1.0);
    // hits per frame with a target in range (kill speed differs between the runs)
    let rate = |o: &Obs| o.hits as f64 / o.target_frames.max(1) as f64;
    let mut failed = Vec::new();
    for &(id, skill, e1_level) in cases {
        for phase in [2usize, 1] {
            let tag = format!("{id} S{} E{phase}", skill + 1);
            // one run: `cast` or not; stats over `window` (frames after the field is set), or over the
            // frames the skill is active when no window is given; returns the observation, the active
            // frames and the raw atk / max hp
            let run = |cast: bool, window: Option<(u32, u32)>| -> (Obs, (u32, u32), f64, f64) {
                let mut sc = top(d, id, skill);
                sc.main_skill_lvl = 7;
                if phase == 1 {
                    sc.evolve_phase = 1;
                    sc.level = e1_level;
                }
                let (mut b, us) = crate::c10o_tests::field_squad(d, vec![sc], 1);
                let u = us[0];
                let f = |x: crate::fp::Fp| x.to_f64();
                let raw = (f(b.world.attrs[u as usize].raw[Attr::Atk.idx()]), f(b.world.attrs[u as usize].raw[Attr::MaxHp.idx()]));
                let mut o = Obs { atk: f64::MIN, hp: f64::MAX, aspd: f64::MIN, bat: f64::MAX, ..Default::default() };
                let mut s = b.skill_state(u).unwrap();
                s.sp = if cast { b.ops[s.def as usize].skill.as_ref().unwrap().sp_cost } else { crate::fp::Fp::ZERO };
                b.set_skill_state(u, s);
                let mut active = (u32::MAX, 0u32);
                // the skill run casts once the unit has hit an enemy (veen S2 stacks on attacks, so
                // the window must hold attacks); the control measures the same absolute frames
                let (mut casted, mut seen) = (!cast, b.sink.out.len());
                for t in 1..=1800u32 {
                    if !casted {
                        let new = String::from_utf8_lossy(&b.sink.out[seen..]).into_owned();
                        seen = b.sink.out.len();
                        let first = new.lines().any(|l| l.contains("\"damage_settle\"") &&
                            serde_json::from_str::<serde_json::Value>(l).is_ok_and(|e| e["src"]["uid"] == u));
                        if first || t == 900 {
                            let on = b.skill_state(u).is_some_and(|s| s.active.is_some());
                            assert!(on || b.cast_skill(u, "manual") || b.cast_skill(u, "auto"), "{tag}: cast {:?}", b.refused);
                            casted = true;
                        }
                    }
                    // the control keeps its bar empty: an auto skill never starts
                    if !cast {
                        let mut s = b.skill_state(u).unwrap();
                        s.sp = crate::fp::Fp::ZERO;
                        b.set_skill_state(u, s);
                    }
                    let before = b.sink.out.len();
                    let targeted = b.select_operator_target(u).is_some();
                    b.tick();
                    let on = b.skill_state(u).is_some_and(|s| s.active.is_some());
                    let inside = match window { Some((a, z)) => (a..=z).contains(&t), None => on };
                    if inside {
                        // this frame's attack starts and hit settlements by the unit
                        let h0 = o.hits;
                        for l in String::from_utf8_lossy(&b.sink.out[before..]).lines() {
                            let Ok(e) = serde_json::from_str::<serde_json::Value>(l) else { continue };
                            if e["src"]["uid"] != u { continue; }
                            if e["kind"] == "attack_start" { o.attacks += 1; }
                            if e["kind"] == "damage_settle" { o.hits += 1; }
                        }
                        o.target_frames += usize::from(targeted);
                        o.hit_frames += usize::from(o.hits > h0);
                    }
                    if cast && on {
                        active = (active.0.min(t), active.1.max(t));
                        if b.world.op_state[u as usize] == crate::systems::combat::OP_SKILL && b.world.op_skill_cast[u as usize].is_some() {
                            o.skill_state_frames += 1;
                        }
                    }
                    if cast && !on && active.1 > 0 {
                        break;
                    }
                    if !inside {
                        continue;
                    }
                    assert!(cast || !on, "{tag}: control skill active at frame {t}");
                    let a = &b.world.attrs[u as usize];
                    o.atk = o.atk.max(f(a.get(Attr::Atk)));
                    o.hp = o.hp.min(f(a.get(Attr::MaxHp)));
                    o.aspd = o.aspd.max(f(a.get(Attr::AttackSpeed)));
                    o.bat = o.bat.min(f(a.get(Attr::BaseAttackTime)));
                }
                assert!(b.refused.is_empty(), "{tag}: {:?}", b.refused);
                (o, active, raw.0, raw.1)
            };
            let (on, active, raw_atk, raw_hp) = run(true, None);
            assert!(active.1 > 0, "{tag}: skill never active");
            let (off, _, _, _) = run(false, Some(active));
            let d_atk = (on.atk - off.atk) / raw_atk;
            let d_hp = (on.hp - off.hp) / raw_hp;
            let (d_aspd, d_bat) = (on.aspd - off.aspd, on.bat - off.bat);
            eprintln!("{tag} frames {active:?} skill {on:?} control {off:?} -> atk {d_atk:+.4} raw, max hp {d_hp:+.4} raw, attack speed {d_aspd:+.2}, base attack time {d_bat:+.3}");
            // the cast leaves the SkillState within its begin animation (one second at most)
            let ok = on.skill_state_frames <= 30 && match (id, skill) {
                ("char_369_bena", 0) => near(d_atk, 0.8) && near(d_hp, -0.5),
                ("char_322_lmlee", 0) => near(d_atk, 0.4) && near(d_hp, 0.0),
                // veen talent 1: atk +talent while she holds transposed energy -- the skill's faster attacks
                // store it sooner than the control does, so the talent value may show in the window
                ("char_4226_veen", 0) => near(d_aspd, 75.0) && (near(d_atk, 0.0) || near(d_atk, veen_t1_atk(d, phase))),
                ("char_4226_veen", 1) => near(d_bat, -0.5) && (!stacks || (1..=9).any(|k| near(d_aspd, 7.0 * k as f64) && near(d_atk, 0.11 * k as f64))),
                // 2 shots per attack at a shorter interval: at least twice the control's hits (one per attack)
                // volleys of several shots land in one frame (the control's never do)
                ("char_1021_kroos2", 1) => near(d_bat, -0.3) && off.hits > 0 && rate(&on) >= 2.0 * rate(&off)
                    && on.hits > on.hit_frames && off.hits == off.hit_frames,
                _ => unreachable!(),
            };
            if !ok {
                failed.push(format!("{tag}: skill {on:?} control {off:?}"));
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("
"));
}

/// Veen talent 1 `atk` at her elite phase (highest candidate unlocked, potential 0).
fn veen_t1_atk(d: &crate::data::GameData, phase: usize) -> f64 {
    d.character_table["char_4226_veen"]["talents"][0]["candidates"].as_array().unwrap().iter()
        .filter(|c| c["unlockCondition"]["phase"].as_u64().is_some_and(|p| p as usize <= phase) && c["requiredPotentialRank"].as_u64().unwrap_or(0) == 0)
        .last().and_then(|c| c["blackboard"].as_array().unwrap().iter().find(|b| b["key"] == "atk")).and_then(|b| b["value"].as_f64()).unwrap()
}

/// Limbus scene "hit taken" (line C 11-23): accessories acc075 / acc076 hold the operatorBuffs row
/// modify_sp[take_damage] with sp 1 (module.json); the effect census never saw it because nothing in
/// its battle is hit. Texas (S2, manual, spCost 40, SP kept below full) stands on ro1_n_1_1 until
/// enemies hit her ten times: with the row every hit gives one SP on its frame, without it none does.
#[test]
fn take_damage_sp_row_gives_one_sp_per_hit() {
    let d = data().expect("local gamedata");
    let row = serde_json::json!({"attributes": {"abnormalAntis": null, "abnormalComboImmunes": null, "abnormalCombos": null, "abnormalFlags": null, "abnormalImmunes": null, "attributeModifiers": []},
        "audioSignal": null, "blackboard": [{"key": "sp", "value": 1.0, "valueStr": null}], "buffKey": "scene_hit_sp#0", "clearAllStackCntWhenTimeUp": false,
        "disableOverride": false, "durationKey": null, "enableInitDirectionFromSource": false, "firstTriggerInterval": -1.0, "independentCharacterSource": false,
        "isDamageMissable": false, "isDurableBuff": false, "isFreezable": false, "isGroundBoundable": false, "isLevitatable": false, "isSilenceable": false,
        "isStunnable": false, "lifeTime": 0.0, "lifeTimeType": 2, "loadFromDB": false, "maxStackCnt": 1, "maxValidStackCnt": -1, "onEventPriority": 0,
        "overrideEffectKey": null, "overrideKey": null, "overrideOnEventPriority": false, "overrideType": 0, "priority": -1, "priorityBBKeys": [],
        "refreshRemainingTimeWhenStackMax": false, "remainingTimeKey": null, "statusResistable": -254, "stripBlackboardParamsWithBuffKey": false,
        "takeSnapshotWhenExtend": false, "templateKey": "modify_sp[take_damage]", "triggerCnt": 0, "triggerInterval": -1.0, "triggerLifeType": 0,
        "waitFirstTriggerInterval": true});
    let run = |with: bool| -> (u32, u32) {
        let id = "char_102_texas";
        let sc = top(d, id, 1);
        let mut s: crate::snapshot::Snapshot = serde_json::from_value(serde_json::json!({
            "schema": crate::snapshot::SCHEMA, "stageId": "ro1_n_1_1", "levelId": "Obt/Roguelike/RO1/level_rogue1_1-1", "difficulty": "NORMAL",
            "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": "rogue_1", "seed": 1}},
            "squad": [], "deployScript": [], "maxTicks": 36000,
            "operatorBuffs": if with { serde_json::json!([{"char": id, "buffs": [row.clone()]}]) } else { serde_json::json!([]) }
        })).unwrap();
        s.squad = vec![sc];
        let b0 = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
        s.deploy_script = crate::sweep::auto_deploy(&b0.level, &b0.ops);
        let mut b: crate::c10o_tests::B = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
        assert!(b.refused.is_empty(), "{:?}", b.refused);
        let (mut hits, mut gains) = (0u32, 0u32);
        for _ in 0..36000 {
            let Some(u) = b.cards[0].on_field else { b.tick(); continue };
            // keep the bar well below full so a gain is never clipped
            let mut k = b.skill_state(u).unwrap();
            if k.sp > crate::fp::Fp::from_int(20) {
                k.sp = crate::fp::Fp::ZERO;
                b.set_skill_state(u, k);
            }
            let before = (b.world.hp[u as usize], b.skill_state(u).unwrap().sp);
            b.tick();
            if !b.world.alive[u as usize] || b.cards[0].on_field != Some(u) {
                break;
            }
            let (hp, sp) = (b.world.hp[u as usize], b.skill_state(u).unwrap().sp);
            if hp < before.0 {
                hits += 1;
                if sp - before.1 >= crate::fp::Fp::from_int(1) {
                    gains += 1;
                }
            }
            if hits >= 10 {
                break;
            }
        }
        assert!(b.refused.is_empty(), "{:?}", b.refused);
        (hits, gains)
    };
    let (h0, g0) = run(false);
    let (h1, g1) = run(true);
    eprintln!("hit sp: without row {g0}/{h0} hit frames gained >= 1 SP, with row {g1}/{h1}");
    assert!(h0 >= 10 && h1 >= 10, "texas must be hit ten times ({h0}, {h1})");
    assert!(g0 <= 2, "without the row hits give no SP ({g0}/{h0})");
    assert!(g1 >= h1 - 1, "with the row every hit gives one SP ({g1}/{h1})");
}

/// operatorBuffs `abilities` (Limbus accessories carrying an original talent, team lead 11-23): Reinhardt's
/// talent 1 (char_373_lionhd: attack +4% per enemy in attack range, up to 6) given to Texas acts on Texas.
/// The same field runs without and with the ability (no skill cast); while enemies stand in her range the
/// attack rises by 0.04 x (enemies in range) of the raw attack, and only with the ability.
#[test]
fn operator_ability_gives_the_wearer_another_operators_talent() {
    use crate::attributes::Attr;
    let d = data().expect("local gamedata");
    let cand = d.character_table["char_373_lionhd"]["talents"][0]["candidates"].as_array().and_then(|a| a.last()).cloned().expect("lionhd talent 1");
    let id = "char_102_texas";
    let run = |with: bool| -> (f64, Vec<String>) {
        let ops = if with {
            serde_json::json!([{"char": id, "buffs": [], "abilities": [{"fromChar": "char_373_lionhd", "talentIndex": 0, "candidate": cand.clone()}]}])
        } else {
            serde_json::json!([])
        };
        let mut s: crate::snapshot::Snapshot = serde_json::from_value(serde_json::json!({
            "schema": crate::snapshot::SCHEMA, "stageId": "ro1_n_1_1", "levelId": "Obt/Roguelike/RO1/level_rogue1_1-1", "difficulty": "NORMAL",
            "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": "rogue_1", "seed": 1}},
            "squad": [], "deployScript": [], "maxTicks": 36000, "operatorBuffs": ops
        })).unwrap();
        s.squad = vec![top(d, id, 1)];
        let b0 = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
        s.deploy_script = crate::sweep::auto_deploy(&b0.level, &b0.ops);
        let mut b: crate::c10o_tests::B = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
        let mut best = 0.0f64;
        for _ in 0..3600 {
            b.tick();
            let Some(u) = b.cards[0].on_field else { continue };
            let a = &b.world.attrs[u as usize];
            let raw = a.raw[Attr::Atk.idx()].to_f64();
            best = best.max(a.get(Attr::Atk).to_f64() / raw - 1.0);
        }
        (best, b.refused.iter().map(|(_, r)| r.clone()).collect())
    };
    let (off, r0) = run(false);
    let (on, r1) = run(true);
    eprintln!("lionhd talent on texas: attack over raw without {off:+.4}, with {on:+.4}; refused {r1:?}");
    assert!(r0.is_empty() && r1.is_empty(), "{r0:?} {r1:?}");
    let k = (on - off) / 0.04;
    assert!((k - k.round()).abs() < 0.01 && (1.0..=6.0).contains(&k.round()), "attack +0.04 x enemies in range expected: {off} -> {on}");
}


/// C47: a fan row whose template creates another buff at run time (logos_t_2 -> logos_t_2[core], acc017 /
/// acc062) binds that child through the fan door: no refusal, and the target gets magic resistance -10
/// from it. Texas carries the row on ro1_n_1_1 until her attacks have put it on an enemy.
#[test]
fn fan_row_runtime_child_binds_through_the_fan_door() {
    let d = data().expect("local gamedata");
    let row = serde_json::json!({"attributes": {"abnormalAntis": null, "abnormalComboImmunes": null, "abnormalCombos": null, "abnormalFlags": null, "abnormalImmunes": null, "attributeModifiers": []},
        "audioSignal": null, "blackboard": [{"key": "magic_resistance", "value": -10.0, "valueStr": null}, {"key": "duration", "value": 5.0, "valueStr": null},
        {"key": "atk_addition", "value": 0.0, "valueStr": null}], "buffKey": "scene_logos#0", "clearAllStackCntWhenTimeUp": false,
        "disableOverride": false, "durationKey": null, "enableInitDirectionFromSource": false, "firstTriggerInterval": -1.0, "independentCharacterSource": false,
        "isDamageMissable": false, "isDurableBuff": false, "isFreezable": false, "isGroundBoundable": false, "isLevitatable": false, "isSilenceable": false,
        "isStunnable": false, "lifeTime": 0.0, "lifeTimeType": 2, "loadFromDB": false, "maxStackCnt": 1, "maxValidStackCnt": -1, "onEventPriority": 0,
        "overrideEffectKey": null, "overrideKey": null, "overrideOnEventPriority": false, "overrideType": 0, "priority": -1, "priorityBBKeys": [],
        "refreshRemainingTimeWhenStackMax": false, "remainingTimeKey": null, "statusResistable": -254, "stripBlackboardParamsWithBuffKey": false,
        "takeSnapshotWhenExtend": false, "templateKey": "logos_t_2", "triggerCnt": 0, "triggerInterval": -1.0, "triggerLifeType": 0,
        "waitFirstTriggerInterval": true});
    let id = "char_102_texas";
    let mut s: crate::snapshot::Snapshot = serde_json::from_value(serde_json::json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "ro1_n_1_1", "levelId": "Obt/Roguelike/RO1/level_rogue1_1-1", "difficulty": "NORMAL",
        "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": "rogue_1", "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000,
        "operatorBuffs": [{"char": id, "buffs": [row]}]
    })).unwrap();
    s.squad = vec![top(d, id, 1)];
    let b0 = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
    s.deploy_script = crate::sweep::auto_deploy(&b0.level, &b0.ops);
    let mut b: crate::c10o_tests::B = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let mut seen = 0usize;
    let mut child = None;
    for _ in 0..9000 {
        b.tick();
        assert!(b.refused.is_empty(), "{:?}", b.refused);
        let ev = events(&b);
        child = ev[seen..].iter().find(|e| e["kind"] == "buff_add" && e["logic"]["buff_key"].as_str().is_some_and(|k| k.contains("logos_t_2[core]"))).cloned();
        seen = ev.len();
        if child.is_some() {
            break;
        }
    }
    let child = child.expect("logos_t_2[core] never reached an enemy");
    assert_eq!(child["dst"]["side"], "enemy", "{child}");
    let mods = child["post"]["attribute_state"]["magic_resistance"]["modifiers"].as_array().cloned().unwrap_or_default();
    let values: Vec<f64> = mods.iter().filter_map(|m| m["value_raw"].as_i64()).map(|r| r as f64 / 4294967296.0).collect();
    eprintln!("logos_t_2[core] on {}: magic resistance modifiers {values:?}", child["dst"]["class"]);
    assert!(values.iter().any(|v| (v + 10.0).abs() < 1e-6), "magic resistance -10 expected: {child}");
}

/// C59 (team lead 11-23: kroos2 S2 stopped attacking): every skill whose ActiveBuffAbility waits on its
/// buffs (`_waitForCasting` + `_checkBuffEarlyFinish`) and has a `switch_mode*` root BuffData, cast on RO1
/// 1-1 after the unit's first hit: while it is active the unit leaves the SkillState within one second
/// and keeps hitting. Each row prints the unit's hits against a no-cast control over the same frames.
#[test]
fn waiting_switch_mode_skills_leave_the_skill_state() {
    let Some(d) = data() else { return };
    let mut cands: Vec<(String, usize, String, String)> = Vec::new();
    for (ch, c) in d.character_table.as_object().unwrap() {
        if !ch.starts_with("char_") { continue; }
        for (i, s) in c["skills"].as_array().into_iter().flatten().enumerate() {
            let Some(sid) = s["skillId"].as_str() else { continue };
            let Ok(Some(input)) = crate::opskill::active_buff_cast_asset(sid) else { continue };
            let wait = crate::active_buff_wait::original_bool(input, "_waitForCasting").unwrap_or(false)
                && crate::active_buff_wait::original_bool(input, "_checkBuffEarlyFinish").unwrap_or(false);
            let roots: Vec<String> = input.buffs.as_array().into_iter().flatten()
                .filter_map(|r| r["templateKey"].as_str().map(str::to_owned)).collect();
            if !roots.iter().any(|t| t.starts_with("switch_mode")) { continue; }
            if !wait { continue; }
            cands.push((ch.clone(), i, sid.to_owned(), format!("wait {wait} roots {roots:?}")));
        }
    }
    eprintln!("{} candidates", cands.len());
    assert!(cands.len() >= 4, "candidates {cands:?}");
    let mut rows = Vec::new();
    for (ch, i, sid, info) in &cands {
        let Some(sc0) = crate::opcombo::entry(d, ch, *i) else { continue };
        let run = |cast: bool, win: Option<(u32, u32)>| -> Option<(usize, usize, (u32, u32), bool, u32, String)> {
            let mut sc = sc0.clone();
            sc.main_skill_lvl = 7;
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::c10o_tests::field_squad(d, vec![sc], 1)));
            let Ok((mut b, us)) = r else { return None };
            let u = us[0];
            let tpl = b.world.op[u as usize].as_ref().unwrap().template as usize;
            let literal = b.ops[tpl].skill.as_ref().and_then(|s| s.prefab.as_ref()).is_some_and(|p| p.active_buff_text.is_some());
            if !b.refused.is_empty() { return Some((0, 0, (0, 0), literal, 0, format!("refused {:?}", b.refused.first()))); }
            let mut s = b.skill_state(u)?;
            s.sp = if cast { b.ops[s.def as usize].skill.as_ref()?.sp_cost } else { crate::fp::Fp::ZERO };
            b.set_skill_state(u, s);
            let (mut casted, mut seen) = (!cast, b.sink.out.len());
            let (mut hits, mut atts, mut active, mut stuck) = (0usize, 0usize, (u32::MAX, 0u32), 0u32);
            for t in 1..=1800u32 {
                let new = String::from_utf8_lossy(&b.sink.out[seen..]).into_owned();
                seen = b.sink.out.len();
                let mine = |k: &str| new.lines().filter(|l| l.contains(k)).filter(|l|
                    serde_json::from_str::<serde_json::Value>(l).is_ok_and(|e| e["src"]["uid"] == u && e["src"]["side"] == "ally")).count();
                let (h, a) = (mine("\"damage_settle\""), mine("\"attack_start\""));
                let inside = match win { Some((x, z)) => (x..=z).contains(&t), None => b.skill_state(u).is_some_and(|s| s.active.is_some()) };
                if inside { hits += h; atts += a; }
                if !casted && (h > 0 || t == 900) {
                    let on = b.skill_state(u).is_some_and(|s| s.active.is_some());
                    if !(on || b.cast_skill(u, "manual") || b.cast_skill(u, "auto")) { return Some((0, 0, (0, 0), literal, 0, format!("cast failed {:?}", b.refused.first()))); }
                    casted = true;
                }
                if !cast { let mut s = b.skill_state(u)?; s.sp = crate::fp::Fp::ZERO; b.set_skill_state(u, s); }
                b.tick();
                let on = b.skill_state(u).is_some_and(|s| s.active.is_some());
                if cast && on {
                    active = (active.0.min(t), active.1.max(t));
                    if b.world.op_state[u as usize] == crate::systems::combat::OP_SKILL && b.world.op_skill_cast[u as usize].is_some() { stuck += 1; }
                }
                if cast && !on && active.1 > 0 { break; }
            }
            Some((hits, atts, active, literal, stuck, format!("skill-state frames {stuck}, refused {}", b.refused.len())))
        };
        let Some((h1, a1, w, literal, stuck, note)) = run(true, None) else { continue };
        if w.1 == 0 { rows.push(format!("{ch} {sid} literal {literal} {info}: no active window ({note})")); continue; }
        let Some((h0, a0, _, _, _, _)) = run(false, Some(w)) else { continue };
        let flag = if stuck > 30 { "STUCK" } else { "ok" };
        rows.push(format!("{flag} {ch} {sid} literal {literal} frames {w:?} hits {h1} (control {h0}) attack_start {a1} (control {a0}) {note} {info}"));
    }
    for r in &rows { eprintln!("{r}"); }
    let bad: Vec<_> = rows.iter().filter(|r| r.starts_with("STUCK")).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

/// (b) stackable vulnerability / guard (team lead 11-23): DamageScale `_isStackable` (, used by
/// ray_t_1, vvana_t_1, enemy_fireseed...) scales by the executing buff's stack count: 1 + max(0, v) * n, or
/// one-minus max(0, 1 - v * n), n capped by maxValidStackCnt when `_isValidStackCnt`. A taken-damage buff
/// compiled from the native node, with the stacks set, scales a 10-point true hit.
#[test]
fn stackable_damage_scale_counts_the_buff_stacks() {
    use crate::fp::Fp;
    use serde_json::json;
    let Some(d) = data() else { return };
    for (one_minus, valid, v, stacks, cap, want) in [
        (false, false, 0.1, 3, -1, 13),
        (true, false, 0.2, 2, -1, 6),
        (true, true, 0.2, 5, 3, 4),
        (true, false, 0.3, 4, -1, 0),
        (false, true, 0.25, 4, 2, 15),
    ] {
        let (mut b, src) = crate::c10o_tests::field(d, top(d, "char_102_texas", 0), 1);
        let dst = b.live_enemies[0];
        b.world.hp[dst as usize] = Fp::from_int(10000);
        b.world.abnormal[dst as usize] = 0;
        let node = json!({"$type": "Torappu.Battle.Action.Nodes+DamageScale, Assembly-CSharp", "_filterDamageType": false,
            "_damageMask": "NONE", "_filterApplyWay": false, "_applyWayFilter": "NONE", "_filterModifierKey": false,
            "_modifierKey": "", "_isOneMinus": one_minus, "_isStackable": true, "_isValidStackCnt": valid,
            "_cachedDeltaValueToBBKey": "", "_customKey": ""});
        let key = if one_minus { "damage_resistance" } else { "damage_scale" };
        let g = crate::nodes::compile("stack_scale", &json!({"eventToActions": {"ON_TAKE_DAMAGE": [node]}}),
            &|k| (k == key).then_some(v), &|_| None).expect("stackable DamageScale compiles");
        let mut spec = crate::buff::BuffSpec::simple("stack_scale", crate::buff::SourceKind::Relic, None, vec![]);
        spec.max_stack = 9;
        spec.max_valid_stack = cap;
        b.graph_ev_mask |= g.ev_mask();
        spec.graph = Some(std::sync::Arc::new(g));
        let spec = b.buffs.register(spec);
        let id = b.add_buff(spec, dst, Some(src)).expect("buff");
        b.buffs.insts[id as usize].stack = stacks;
        let pre = b.world.hp[dst as usize];
        b.deal_damage(src, dst, Fp::from_int(10), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
        let taken = pre - b.world.hp[dst as usize];
        assert!((taken.to_f64() - want as f64).abs() < 0.01, "taken {} one_minus {one_minus} valid {valid} v {v} stacks {stacks} cap {cap}", taken.to_f64());
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }
}

/// (b) ego005 (team lead 11-23: a row counts once its effect is seen): the two original GlobalBuffs
/// halfidle_atk_up[during_skill] (atk 0.25) and halfidle_dmg_resistance[during_skill] (damage_resistance
/// -0.15, one-minus: taken x1.15), on Melantha (S1, 20 s) on Sami 2-1 against a no-relic control. Before the
/// skill both take a 100-point true hit whole and have the same atk; during it the relic run has +0.25 of
/// the raw atk more and takes 115.
#[test]
fn ego005_rows_scale_atk_and_taken_damage_during_the_skill() {
    use crate::attributes::Attr;
    use crate::fp::Fp;
    use serde_json::json;
    let Some(d) = data() else { return };
    let row = |key: &str, k: &str, v: f64| json!({"key": "global_buff_normal", "blackboard": [
        {"key": "key", "value": 0.0, "valueStr": key}, {"key": k, "value": v, "valueStr": null}]});
    let snap = |relic: bool| -> crate::snapshot::Snapshot {
        let relics = if relic {
            json!([{"relicData": {"id": "rogue_limbus_relic_ego005", "buffs": [
                row("halfidle_atk_up[during_skill]", "atk", 0.25),
                row("halfidle_dmg_resistance[during_skill]", "damage_resistance", -0.15)]}, "layer": 0}])
        } else {
            json!([])
        };
        serde_json::from_value(json!({
            "schema": crate::snapshot::SCHEMA, "stageId": "ego005", "levelId": "Obt/Roguelike/RO3/level_rogue3_2-1", "difficulty": "NORMAL",
            "roguelikeInput": {"shield": 0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType": 0, "topicId": "rogue_3", "seed": 1}, "relicBuffs": relics},
            "squad": [{"charId": "char_208_melan", "evolvePhase": 1, "level": 55, "mainSkillLvl": 7, "skillIndex": 0, "potentialRank": 0, "favorPoint": 0}],
            "deployScript": [{"tick": 0, "charId": "char_208_melan", "row": 2, "col": 3, "direction": "UP"}],
            "maxTicks": 36000
        })).unwrap()
    };
    let mut got = Vec::new();
    for relic in [false, true] {
        let mut b = crate::battle::Battle::new_with(d, &snap(relic), crate::event::NullSink, false, crate::battle::BattleOpts::default()).unwrap();
        b.cost = 9999;
        for _ in 0..300 {
            if !b.live_ops.is_empty() {
                break;
            }
            b.tick();
        }
        let u = *b.live_ops.first().expect("melantha deployed");
        for _ in 0..30 {
            b.tick();
        }
        let hit = |b: &mut crate::battle::Battle<crate::event::NullSink>| {
            b.world.hp[u as usize] = Fp::from_int(5000);
            b.deal_damage(u, u, Fp::from_int(100), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
            (Fp::from_int(5000) - b.world.hp[u as usize]).to_f64()
        };
        let atk = |b: &crate::battle::Battle<crate::event::NullSink>| b.world.attrs[u as usize].get(Attr::Atk).to_f64();
        let off = (atk(&b), hit(&mut b));
        let raw = b.world.attrs[u as usize].raw[Attr::Atk.idx()].to_f64();
        let mut s = b.skill_state(u).unwrap();
        s.sp = b.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;
        b.set_skill_state(u, s);
        assert!(b.cast_skill(u, "manual") || b.cast_skill(u, "auto"), "cast {:?}", b.refused);
        for _ in 0..30 {
            b.tick();
        }
        assert!(b.skill_state(u).is_some_and(|s| s.active.is_some()), "relic {relic}: skill not active");
        let on = (atk(&b), hit(&mut b));
        assert!(b.refused.is_empty(), "relic {relic}: {:?}", b.refused);
        eprintln!("relic {relic}: before the skill atk {:.1} taken {:.1}; during atk {:.1} taken {:.1}", off.0, off.1, on.0, on.1);
        got.push((off, on, raw));
    }
    let (c, r) = (got[0], got[1]);
    assert!((c.0 .0 - r.0 .0).abs() < 0.5 && (c.0 .1 - 100.0).abs() < 0.01 && (r.0 .1 - 100.0).abs() < 0.01, "{got:?}");
    assert!((c.1 .1 - 100.0).abs() < 0.01 && (r.1 .1 - 115.0).abs() < 0.01, "taken during the skill {got:?}");
    assert!(((r.1 .0 - c.1 .0) - 0.25 * c.2).abs() < 1.0, "atk during the skill {got:?}");
}
