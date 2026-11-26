//! C17 tests: the normal-attack cast timing (`attack_timing.rs`, data
//! `attack_timing.json`), the operator cast (spell at the pre-delay, not
//! ready while casting, ATTACK held until the escape time, stun / mode
//! switch interrupts, dead target ends the cast, the finish callback
//! chains), and the enemy strike at its pre-delay -- each behind its

use crate::attack_timing::{self, Rec, Timing};

use crate::c10o_tests::{data, events, field, top, B};
use crate::fp::Fp;
use crate::systems::combat::{OP_ATTACK, OP_BORN, OP_COMBAT, OP_IDLE};
use crate::world::Uid;
use serde_json::{json, Value};

fn f(x: f64) -> Fp {
    Fp::from_data(x)
}

/// Frames a count-down of `t` takes at 30 fps (the C13 `ceil`).
pub(crate) fn frames(t: Fp) -> u32 {
    let dt = Fp::from_ratio(1, 30);
    let (mut r, mut k) = (t, 0);
    while r > Fp::ZERO {
        r -= dt;
        k += 1;
    }
    k
}

/// As `frames` with the enemy slot's `MathUtil.IsZero` tolerance.
/// Enemy strike delay in ticks after the cast frame: AsyncUtil.WaitForFixedSeconds(FP)
///  counts max(1, RoundToInt(pre / deltaPlayTime)) frames, stepped from the
/// next frame (P3 D1, tb10 hound 0.6 s: cast 506, hit 525).
fn frames_iz(t: Fp) -> u32 {
    let dt = Fp::from_f32(0.0333333);
    crate::g3f::round_fp_to_i32(t.div(dt)).max(1) as u32 + 1
}

#[test]
fn timing_scales_the_clip_to_the_attack_time() {
    // UpdatePlaybackSpeed: scale = max(cooldown / clip, 0.1),
    // min `_maxAnimScale` when >= 0; m_preDelay = event / `_preDelay` x scale.
    let t = Timing { clip: Some(f(1.0)), hit: Some(f(0.5)), wait_event: true, max_anim_scale: f(-1.0), escape: Fp::ZERO, reselect: false, three: None, nopre: None, spells: [Fp::ZERO; crate::attack_timing::MAX_SPELLS], n_spells: 0 };
    assert_eq!(t.times(f(1.2)), (f(1.0).mul(f(1.2).div(f(1.0))), f(0.5).mul(f(1.2).div(f(1.0)))));
    let capped = Timing { max_anim_scale: f(1.0), ..t };
    assert_eq!(capped.times(f(1.2)), (f(1.0), f(0.5)), "_maxAnimScale 1: the clip plays at its own speed");
    let tenth = Timing { clip: Some(f(10.0)), hit: Some(f(5.0)), ..t };
    let (d, p) = tenth.times(f(0.5));
    assert_eq!((d, p), (f(10.0).mul(Fp::from_ratio(1, 10)), f(5.0).mul(Fp::from_ratio(1, 10))), "scale floor 0.1");
    // no clip (GetAnimationTime false): m_attackTime = the cooldown, scale 1
    let none = Timing { clip: None, hit: Some(f(0.3)), wait_event: false, ..t };
    assert_eq!(none.times(f(1.0)), (f(1.0), f(0.3)));
    assert_eq!(Timing { hit: None, ..none }.times(f(1.0)), (f(1.0), f(1.0)), "waits the whole cast");
    // a clip without OnAttack under `_waitForAttackEvent`: the cast end
    assert_eq!(Timing { hit: None, ..t }.times(f(1.2)).1, t.times(f(1.2)).0);
}

#[test]
fn extracted_records_follow_the_native_rules() {
    // beagle: front OnAttack 0.5, back 0.4667 -> `back` (facing UP).
    let r = attack_timing::lookup("char_122_beagle", "Default", "Attack").expect("beagle record");
    assert!(r.wait_event && r.refused.is_none());
    let front = attack_timing::compile(Some(r), false).unwrap();
    let back = attack_timing::compile(Some(r), true).unwrap();
    assert_eq!(front.hit, Some(f(0.5)));
    assert_ne!(front.hit, back.hit, "the back skeleton's event");
    // melan: empty `_animKey` -> no clip, not refused (m_attackTime = cooldown)
    let m = attack_timing::compile(attack_timing::lookup("char_208_melan", "Default", "Attack"), false).unwrap();
    assert_eq!(m.clip, None);
    // both bindings path forms
    assert!(attack_timing::lookup_path("enemy_1007_slime/Default/Body/Combat").is_some());
    assert!(attack_timing::lookup_path("enemy_10007_trspsb/Modes/Default/Body/Combat").is_some());
    // `_timeMode` != 0 is refused (the cooldown is not the attack time)
    let tm = attack_timing::lookup("enemy_10003_trwlpl", "Default", "Attack").expect("trwlpl");
    assert!(attack_timing::compile(Some(tm), false).unwrap_err().contains("_timeMode"));
    assert_eq!(attack_timing::compile(None, false).unwrap_err(), "no attack slot record");
}

/// Make `e` blocked by `op`, ready the attack and start one cast; returns
/// the events of that update.
pub(crate) fn start(b: &mut B, op: Uid, e: Uid) -> Vec<Value> {
    let (o, eu) = (op as usize, e as usize);
    b.world.blocked_by[eu] = Some(op);
    b.world.block_seq[eu] = 0;
    b.world.op_cast[o] = None;
    if let Some(a) = b.world.attack[o].as_mut() {
        a.timer.remaining = Fp::ZERO;
    }
    if b.world.op_state[o] == OP_BORN {
        b.world.op_state[o] = OP_IDLE;
    }
    // Each start is a fresh search window: the SelectorTrigger find-target
    // ticker (P3 D2/D7) re-arms 3 frames after any search, and these tests
    // start several casts in one frame.
    b.op_search_next.retain(|k, _| k.0 != op);
    b.sink.out.clear();
    b.operator_update(op);
    events(b)
}

pub(crate) fn hits(ev: &[Value], src: Uid) -> usize {
    ev.iter().filter(|e| e["kind"] == "damage_settle" && e["src"]["uid"] == json!(src)).count()
}

/// texas on RO1 1-1 with one enemy, and the timing of the slot she casts
/// on a blocked enemy (`_combat` in COMBAT, else `_attack`).
fn texas() -> Option<(B, Uid, Uid, Timing)> {
    let d = data()?;
    let (mut b, op) = field(d, top(d, "char_102_texas", 0), 1);
    let e = b.live_enemies[0];
    start(&mut b, op, e);
    let slot = if b.world.op_state[op as usize] == OP_COMBAT { "Combat" } else { "Attack" };
    let tm = attack_timing::compile(attack_timing::lookup("char_102_texas", "Default", slot), false).expect("texas timing");
    b.world.op_cast[op as usize] = None;
    Some((b, op, e, tm))
}

#[test]
fn operator_spell_lands_at_the_pre_delay() {
    let Some((mut b, op, e, tm)) = texas() else { return };
    let period = b.world.attack[op as usize].unwrap().timer.period;
    let (dur, pre) = tm.times(period);
    assert!(pre > Fp::ZERO && pre < dur, "texas: hit inside the cast ({pre:?} / {dur:?})");
    let ev = start(&mut b, op, e);
    assert_eq!(ev.iter().filter(|x| x["kind"] == "attack_start" && x["src"]["uid"] == json!(op)).count(), 1, "attack_start at the cast start");
    assert_eq!(hits(&ev, op), 0, "no hit at the cast start");
    // P3 D9: texas waits for the attack event (scheduler::cast_pre_delay_wait):
    // ceil(pre / dt) whole frames.
    assert!(tm.wait_event);
    let k = frames(pre);
    for i in 1..k {
        b.sink.out.clear();
        b.operator_update(op); b.phase_native_coroutines();
        assert_eq!(hits(&events(&b), op), 0, "frame {i} < {k}");
    }
    b.sink.out.clear();
    b.operator_update(op); b.phase_native_coroutines();
    assert_eq!(hits(&events(&b), op), 1, "the spell at the pre-delay (frame {k})");
    assert!(b.world.op_cast[op as usize].as_ref().is_some_and(|c| c.hit.is_none()), "the cast runs on to its end");
    // ThreePartOneshotAnimation: the first attack of a state entry plays
    // the begin clip first -> a later hit (texas Attack_Start 0.5 s)
    assert!(tm.three.is_some_and(|t| t.begin.is_some() && t.begin_first_only));
    let (_, pre_first) = tm.times_first(period, true);
    assert!(pre_first > pre);
    b.world.op_state[op as usize] = OP_IDLE;
    start(&mut b, op, e);
    assert_eq!(b.world.op_cast[op as usize].as_ref().map(|c| c.hit_left), Some(tm.pre_wait(period, true, pre_first, b.dt)), "IDLE -> ATTACK / COMBAT: firstAttack");
    // The begin clip is a WaitForFixedSeconds of its own (PC c6-texas: 11 + 10 - 1 frames, not ceil(20.3)).
    assert_eq!(tm.three_pre_wait(period, true, b.dt), Some(b.dt.mul(Fp::from_int(20))));
    assert_eq!(tm.three_pre_wait(period, false, b.dt), None);
}

#[test]
fn a_ready_attack_chains_at_the_cast_end_and_attack_holds_until_the_escape() {
    let Some((mut b, op, e, tm)) = texas() else { return };
    let o = op as usize;
    let period = b.world.attack[o].unwrap().timer.period;
    let (dur, _) = tm.times(period);
    start(&mut b, op, e);
    let st = b.world.op_state[o];
    assert!(st == OP_ATTACK || st == OP_COMBAT);
    // the next attack_start: at the cast end when the cooldown is ready by
    // then (finish callback -> _NextAttackOrExit), else one frame after it
    let mut n = 0u32;
    loop {
        b.sink.out.clear();
        b.operator_update(op);
        n += 1;
        if events(&b).iter().any(|x| x["kind"] == "attack_start" && x["src"]["uid"] == json!(op)) {
            break;
        }
        assert!(n < 300);
        // not ready while casting: no attack before the cast end
        if b.world.op_cast[o].is_some() {
            assert_eq!(b.world.op_state[o], st, "the state holds while the cast runs");
        }
    }
    // A-9701: default M1 uses the rounded final wait, with no extra FSM
    // frame. The native seconds/epsilon clauses have separate tests.
    let want = crate::systems::scheduler::attack_interval_frames(dur.max(period));
    assert_eq!(n, want, "gap for cast {dur:?} / period {period:?}");
    // the target leaves: ATTACK / COMBAT stay until fixedPlayTime >= exit
    for _ in 0..300 {
        if b.world.op_cast[o].is_none() {
            break;
        }
        if let Some(a) = b.world.attack[o].as_mut() {
            a.timer.remaining = a.timer.period;
        }
        b.operator_update(op);
    }
    assert!(b.world.op_cast[o].is_none());
    b.world.blocked_by[e as usize] = None;
    b.world.alive[e as usize] = false;
    if let Some(a) = b.world.attack[o].as_mut() {
        a.timer.remaining = Fp::ZERO;
    }
    b.world.op_exit_at[o] = b.play_time + f(0.5);
    b.operator_update(op);
    assert_eq!(b.world.op_state[o], st, "escape time not reached");
    b.world.op_exit_at[o] = b.play_time;
    b.operator_update(op);
    assert_eq!(b.world.op_state[o], OP_IDLE);
}

#[test]
fn stun_and_a_dead_target_end_the_cast_without_a_spell() {
    let Some((mut b, op, e, tm)) = texas() else { return };
    let o = op as usize;
    let k = frames(tm.times_first(b.world.attack[o].unwrap().timer.period, true).1);
    // stun: STUN interrupts the cast
    start(&mut b, op, e);
    assert!(b.world.op_cast[o].is_some());
    b.world.abnormal[o] |= crate::buff::ABN_STUNNED;
    b.operator_update(op); b.phase_native_coroutines();
    assert!(b.world.op_cast[o].is_none(), "interrupted");
    b.world.abnormal[o] &= !crate::buff::ABN_STUNNED;
    b.sink.out.clear();
    for _ in 0..k {
        if let Some(a) = b.world.attack[o].as_mut() {
            a.timer.remaining = a.timer.period;
        }
        b.operator_update(op); b.phase_native_coroutines();
    }
    assert_eq!(hits(&events(&b), op), 0, "no spell after the interrupt");
    // dead before the spell: FinishIfNot(2) -- no spell, the cast ends and
    // writes the exit time
    start(&mut b, op, e);
    b.world.alive[e as usize] = false;
    b.sink.out.clear();
    b.world.op_exit_at[o] = Fp::ZERO;
    for _ in 0..k {
        if let Some(a) = b.world.attack[o].as_mut() {
            a.timer.remaining = a.timer.period;
        }
        b.operator_update(op); b.phase_native_coroutines();
    }
    assert_eq!(hits(&events(&b), op), 0);
    assert!(b.world.op_cast[o].is_none(), "the cast ended at the spell");
    assert_eq!(b.world.op_exit_at[o], b.play_time + tm.escape);
}

#[test]
fn a_mode_switch_detaches_the_running_cast() {
    let Some(d) = data() else { return };
    // durnar S2 switches into its skill mode through the skill prefab buffs
    let (mut b, op) = field(d, top(d, "char_260_durnar", 1), 1);
    let e = b.live_enemies[0];
    start(&mut b, op, e);
    assert!(b.world.op_cast[op as usize].is_some());
    if let Some(o) = b.world.op[op as usize].as_mut() {
        o.skill.as_mut().expect("skill").sp = Fp::from_int(1000);
    }
    assert!(b.cast_skill(op, "manual"));
    assert!(b.world.op_cast[op as usize].is_none(), "UnitMode.OnInactivate detaches the old mode's attack");
}

#[test]
fn enemy_strike_lands_at_the_slot_pre_delay() {
    let Some(d) = data() else { return };
    let run = |_unused_config: u32| -> Option<(u32, u32, Fp)> {
        let (mut b, _op) = field(d, top(d, "char_102_texas", 0), 1);

        b.sink.out.clear();
        for _ in 0..3000 {
            b.tick();
            if b.outcome.is_some() {
                break;
            }
        }
        let ev = events(&b);
        // the first enemy attack_start and that enemy's next damage_settle
        let s = ev.iter().find(|x| x["kind"] == "attack_start" && x["src"]["side"] == "enemy")?;
        let uid = s["src"]["uid"].as_u64()? as Uid;
        let f0 = s["frame"].as_u64()? as u32;
        let h = ev.iter().find(|x| x["kind"] == "damage_settle" && x["src"]["uid"] == json!(uid) && x["frame"].as_u64().unwrap() as u32 >= f0)?;
        let t = b.world.enemy[uid as usize]?.template as usize;
        let mode = b.world.comp[uid as usize].as_ref().map(|c| c.mode as usize).unwrap_or(0);
        let slot = b.sm_modes[t][mode].combat_own.as_ref()?;
        let pre = slot.timing?.times(b.world.attack[uid as usize]?.timer.period).1;
        Some((f0, h["frame"].as_u64()? as u32, pre))
    };
    let Some((f0, f1, pre)) = run(0) else { panic!("an enemy strike on RO1 1-1") };
    assert_eq!(f1 - f0, frames_iz(pre), "strike {f1} after the cast start {f0} (pre-delay {pre:?})");
    let Some((g0, g1, _)) = run(0) else { panic!("legacy strike") };

}

#[test]
fn nopre_playback_picks_the_clip_by_the_first_attack_flag() {
    // enemy_1010_demon Default/Combat: an empty `_animKey` MeleeAttack
    // (no ability clip: the cast lasts the cooldown) with a
    // NoPreOneshotAnimation -- `_animWithPre` Attack (1.5 s, OnAttack 0.9)
    // on the first attack, `_animNoPre` Attack_NoPre (1.1 s, OnAttack 0.5)
    // after, `_maxAnimScale` 1.
    let r = attack_timing::lookup("enemy_1010_demon", "Default", "Combat").expect("demon record");
    let t = attack_timing::compile(Some(r), false).expect("compiles");
    assert_eq!(t.clip, None);
    let n = t.nopre.expect("nopre playback");
    assert_eq!(n.max_scale, Fp::ONE);
    let (w, n2) = (n.with_pre.expect("with pre"), n.no_pre.expect("no pre"));
    // slow attack: ratio capped at 1, the event at its clip time
    let p = f(2.0);
    assert_eq!(t.times_first(p, true), (p, w.1.unwrap()));
    assert_eq!(t.times_first(p, false), (p, n2.1.unwrap()));
    // fast attack: ratio = period / clip
    let p = f(1.0);
    assert_eq!(t.times_first(p, true), (p, w.1.unwrap().mul(p.div(w.0))));
    assert_eq!(t.times_first(p, false), (p, n2.1.unwrap().mul(p.div(n2.0))));
    // the enemy slot keeps no clip (C13 refused it) but has the timing
    let m = crate::enemy_sm::modes_of("enemy_1010_demon");
    let c = m[0].combat_own.as_ref().expect("combat slot");
    assert!(c.clip.is_none() && c.timing == Some(t));
}

#[test]
fn a_down_bundle_is_chosen_by_the_facing() {
    // char_261_sddrag: ThreePart `_overrideDownAnimation` with
    // `_faceToTarget`; its `_down` clip lengths and events equal the normal
    // ones in the mirror, so the timing does not depend on the facing. The
    // clips differ by name (Attack_Loop_Down vs Attack_Loop), and the facing
    // still picks which one plays (ThreePartOneshotAnimation
    // L40-54): `Three::down` keeps it for the BoneFollower muzzle pose (P3
    // D5), unknown (None) when no facing is given.
    let r = attack_timing::lookup("char_261_sddrag", "Default", "Attack").expect("sddrag record");
    let t = r.three.as_ref().expect("three");
    assert!(t.down.is_some() && t.down_face_to_target && t.down_anims_differ());
    let plain = attack_timing::compile(Some(r), false).unwrap();
    let down = attack_timing::compile_dir(Some(r), false, Some(true)).unwrap();
    assert_eq!((plain.three.unwrap().down, down.three.unwrap().down), (None, Some(true)));
    let strip = |mut x: attack_timing::Timing| { if let Some(t) = x.three.as_mut() { t.down = None; } x };
    assert_eq!(strip(plain), strip(down));
    // a differing down bundle: picked when facing DOWN, refused when the
    // facing is unknown (enemies) or `_faceToTarget` is off (getter not read)
    let mut v: Rec = r.clone();
    let mut th = v.three.clone().unwrap();
    let mut d = th.down.unwrap();
    d.one = d.one.map(|x| x * 2.0);
    th.down = Some(d);
    v.three = Some(th.clone());
    let p = f(1.0);
    let n = attack_timing::compile_dir(Some(&v), false, Some(false)).unwrap().times_first(p, false);
    let dn = attack_timing::compile_dir(Some(&v), false, Some(true)).unwrap().times_first(p, false);
    assert_eq!(n, attack_timing::compile_dir(Some(r), false, Some(false)).unwrap().times_first(p, false));
    assert_ne!(n.1, dn.1, "the down bundle changes the hit point");
    assert!(attack_timing::compile(Some(&v), false).is_err());
    th.down_face_to_target = false;
    v.three = Some(th);
    assert!(attack_timing::compile_dir(Some(&v), false, Some(true)).is_err());
}

#[test]
fn singular_mode_paths_have_timing_records() {
    // enemy_1075_dmgswd keeps its UnitModes under `Mode/` (not `Modes/`):
    // its `_combat` has a record by path and by mode name.
    let r = attack_timing::lookup_path("enemy_1075_dmgswd/Mode/Normal/Body/Combat").expect("Mode/ path");
    assert!(r.refused.is_none() && r.clip.is_some());
    assert!(attack_timing::lookup("enemy_1075_dmgswd", "Normal", "Combat").is_some());
}

/// Review round 1 F1: group attack slots get records (the chosen child plus
/// `group`), and `_fixAnimWhenCooldownSlow` no longer refuses the slot.
#[test]
fn round1_group_slots_and_fix_anim_flag_compile() {
    let w = attack_timing::lookup("char_1035_wisdel", "Default", "Attack").expect("wisdel group slot");
    let g = w.group.as_ref().expect("group");
    assert_eq!((g.class.as_str(), g.select.as_str(), g.children, g.aligned), ("AbilityRandomGroup", "random_diff_from_last", 3, true));
    assert!(g.runtime_select());
    assert!(attack_timing::compile(Some(w), false).is_ok());
    let s = attack_timing::lookup("char_1045_svash2", "Default", "Attack").expect("svash2 group slot");
    let g = s.group.as_ref().unwrap();
    assert_eq!((g.select.as_str(), g.recs.len()), ("random", 3));
    for r in &g.recs {
        assert!(r.three.as_ref().is_some_and(|t| t.fix_anim_when_cooldown_slow));
        assert!(attack_timing::compile(Some(r), false).is_ok(), "{:?}", r.refused);
    }
    let a = attack_timing::lookup("char_1041_angel2", "Default", "Attack").unwrap();
    assert!(a.refused.is_none() && a.three.as_ref().unwrap().fix_anim_when_cooldown_slow);
    assert!(attack_timing::compile(Some(a), false).is_ok());
}

/// Review round 1 (F7): the phalanx trait object and the Default mode's
/// `_generalAbilities` (Disarmed) compile from data/operator_traits.json.
#[test]
fn round1_phalanx_trait_and_default_mode_disarm_compile() {
    use crate::attributes::{Attr, FormulaItem};
    use crate::component::CKind;
    let cand = serde_json::json!({"blackboard": [{"key": "def", "value": 2.0}, {"key": "magic_resistance", "value": 20.0}], "description": ""});
    for ch in ["char_1046_sbell2", "char_4080_lin"] {
        let tp = crate::opcomp::compile_trait(ch, &cand).expect("trait object").expect("trait compiles");
        let mods: Vec<_> = tp.abilities.iter().flat_map(|a| a.kind.buffs().iter().flat_map(|b| b.mods.iter().cloned())).collect();
        assert!(mods.iter().any(|(a, i, v)| *a == Attr::Def && *i == FormulaItem::Multiplier && v.to_f64() == 2.0), "{ch} {mods:?}");
        assert!(mods.iter().any(|(a, i, v)| *a == Attr::MagicResistance && *i == FormulaItem::Addition && v.to_f64() == 20.0), "{ch} {mods:?}");
        assert!(tp.abilities.iter().all(|a| a.mode.is_none()));
        let g: Vec<_> = crate::opcomp::compile_mode_general(ch).into_iter().filter(|(m, _)| *m == 0).flat_map(|(_, r)| r.expect("Default mode general abilities compile").abilities).collect();
        let disarm: Vec<_> = g.iter().filter(|a| matches!(&a.kind, CKind::Passive { buffs } if buffs.iter().any(|b| b.abnormal & crate::buff::ABN_DISARMED_ANY != 0))).collect();
        assert_eq!(disarm.len(), 1, "{ch}");
        assert_eq!(disarm[0].mode, Some(0), "Default mode only");
    }
}

/// Review round 1 (F6): a TrapMode `_tileOptions.overrideObstacleLikeMoveCost`
/// 1 token (trap_001_crate) writes Options.isObstacleLike into its tile
/// (Tile.TryUpdateOptions -> RewriteOptions ), so
/// Tile.get_moveCost gives 1000; passable/buildable as before.
#[test]
fn round1_token_tile_rewrite_sets_obstacle_like() {
    use crate::predefined::TileRewrite;
    use crate::tile_options::{Options, State};
    let o = Options { buildable: 1, passable: 3, obstacle_like: false, advanced: 1, height: 0, force_height: true };
    let mut t = crate::data::Tile { key: "tile_road".into(), kind: crate::data::TileKind::Plain, height_type: 0, buildable: 1, advanced_buildable_mask: 1, passable_mask: 3,
        player_side_mask: 1, blackboard: vec![], native_options: Some(State { origin: o, physical_height: crate::tile_options::PhysicalHeight { base: Some(0.0f32.to_bits()), dynamic: Some(0.0f32.to_bits()), overlap: 0.0f32.to_bits() }, obstacle_like: false, force_height: true, initialized: true }) };
    let crate_rw = TileRewrite { keep_passable: true, keep_buildable: false, passable: 0, buildable: 0, obstacle_like: true, height: None, overlap_height: None };
    assert_eq!(crate_rw.apply(&mut t), Ok(true));
    assert_eq!((t.passable_mask, t.buildable, t.native_options.unwrap().obstacle_like), (3, 0, true));
    assert_ne!(crate::tile_options::current(&t).unwrap(), t.native_options.unwrap().origin, "the tile now differs from its origin");
    assert_eq!(crate_rw.apply(&mut t), Ok(false), "unchanged on a second write");
    t.native_options = None;
    assert!(crate_rw.apply(&mut t).is_err(), "no Options state: refused, not invented");
    let plain = TileRewrite { obstacle_like: false, ..crate_rw };
    assert_eq!(plain.apply(&mut t), Ok(false));
}

/// Review round 1 (F5): 芬's talent 1 object is DeckTalentToAddCardCost
/// (`_selector.onlySelectMe` 1, blackboard cost -1): a deck talent, the
/// card cost delta (DeckTalentToAddCardCost.AssignData ), added
/// after the redeploy floor and clamped at 0 (CalculateRuntimeCardCost
/// ). Other selectors refuse.
#[test]
fn round1_deck_talent_card_cost_delta() {
    let cand = serde_json::json!({"blackboard": [{"key": "cost", "value": -1.0}], "description": "部署费用-1", "prefabKey": "1"});
    assert_eq!(crate::opcomp::deck_card_cost(&cand, "char_123_fang", 0), Some(Ok(-1)));
    assert!(matches!(crate::opcomp::route(&cand, "char_123_fang", 0, None), crate::opcomp::Route::CardCost(-1)));
    assert!(crate::opcomp::deck_card_cost(&cand, "char_4102_threye", 0).is_none(), "not a deck talent");
    let bad = serde_json::json!({"blackboard": [{"key": "cost", "value": -1.0}, {"key": "x", "value": 1.0}], "prefabKey": "1"});
    assert!(crate::opcomp::deck_card_cost(&bad, "char_123_fang", 0).unwrap().is_err(), "an unread blackboard key refuses");
}

