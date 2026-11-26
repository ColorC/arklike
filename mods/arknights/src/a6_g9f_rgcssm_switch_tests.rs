//! A6 g9f: ro5_b_7 `trap_258_rgcssm` (古雕伥) Default-mode general ability
//! `SwitchAnimation` = EmptyAnimatedAbility + ThreePartOneshotAnimation +
//! BuffToOwner(switch_mode_no_restore, mode=1, ON event 3) +
//! BuffDuringCastingFixed(trap_rgcssm_switch_mode[flag], abnormal 5
//! INVINCIBLE). The boss enemy_2123_dyjsww's M2 GlobalAuraAbility
//! ActiveRgcssm (SingleIdTargetValidator trap_258_rgcssm) applies
//! enemy_dyjsww_t[switch_rgcssm], whose TriggerAbility (`_castDirectly`)
//! casts it. ThreePartOneshotAnimation is admitted by
//! `three_part_oneshot::admit` (rule-spec OnCastStart 1013050, DoPlayAnimation
//! d__21 1013e90, InitAnimation 1012c30, UpdatePlaybackSpeed 10133d0).
use crate::{battle::Battle, event::NullSink, fp::Fp, world::Uid};
type B = Battle<NullSink>;

const KEY: &str = "trap_258_rgcssm";
const PATH: &str = "trap_258_rgcssm/Modes/Default/Body/GeneralAbilities/SwitchAnimation";
const LEVEL: &str = "Obt/Roguelike/RO5/level_rogue5_b-7";

fn source() -> crate::prefab::EnemyPrefab {
    crate::predefined_assets::prefab(crate::predefined_assets::entity(KEY).expect("rgcssm prefab is compiled in"))
}

fn three(p: &crate::prefab::EnemyPrefab) -> crate::prefab::Comp {
    p.at(PATH).find(|c| c.class == "ThreePartOneshotAnimation").expect("authored ThreePartOneshotAnimation").clone()
}

/// InitAnimation 1012c30 (ratio = cooldown / (begin + oneshot + end), then
/// `_minAnimScale` / `_maxAnimScale` when >= 0) and DoPlayAnimation d__21
/// (each played part waits its returned length; 猜想: clip x ratio, i.e.
/// the owner animator plays at m_animSpeed = 1 / ratio). Returns
/// (ratio, chain seconds). Test-only model of presentation timing.
fn chain(cooldown: f32, begin: Option<f32>, oneshot: Option<f32>, end: Option<f32>, min: f32, max: f32) -> (f32, f32) {
    let (b, o, e) = (begin.unwrap_or(0.0), oneshot.unwrap_or(0.0), end.unwrap_or(0.0));
    let mut ratio = cooldown / (e + b + o);
    if 0.0 <= min && ratio <= min { ratio = min; }
    if 0.0 <= max && max <= ratio { ratio = max; }
    (ratio, ratio * (b + o + e))
}

/// spine-clips.json: animator animKey -> animName -> main set duration.
fn clip(units: &serde_json::Value, key: &str, anim_key: &str) -> Option<f32> {
    if anim_key.is_empty() { return None; }
    let unit = &units[key];
    let name = unit["animator"]["animations"].as_array()?.iter().find(|a| a["animKey"] == anim_key)?["animName"].as_str()?;
    unit["sets"]["main"]["animations"][name]["duration"].as_f64().map(|v| v as f32)
}

#[test]
// The authored behaviour is admitted with no Behaviour event slot of its
// own; the ordered Buff callbacks keep their indices; every battle-state
// branch of the class refuses explicitly.
fn three_part_oneshot_admission_is_class_level_and_strict() {
    let p = source();
    let c = three(&p);
    assert_eq!(crate::three_part_oneshot::admit(&c, false), Ok(()));
    use crate::common_ability::EventSlot::Compiled;
    assert_eq!(crate::predefined_animated::slots(PATH), Ok(vec![Compiled(0), Compiled(1)]));
    // Owner waiting for the chain's OnAttack: pre-delay would come from
    // the three clips, not from the owner's own (empty) `_animKey`.
    assert!(crate::three_part_oneshot::admit(&c, true).unwrap_err().contains("_waitForAttackEvent"));
    // OnCastStart 1013050 L72-97 turns the owner (Entity.FaceToTarget).
    let mut face = c.clone();
    face.opts.insert("_faceToTarget".into(), 1.into());
    assert!(crate::three_part_oneshot::admit(&face, false).unwrap_err().contains("_faceToTarget"));
    let mut face_bool = c.clone();
    face_bool.opts.insert("_faceToTarget".into(), true.into());
    assert!(crate::three_part_oneshot::admit(&face_bool, false).is_err());
    let mut unknown = c.clone();
    unknown.opts.insert("_notAField".into(), 1.into());
    assert!(crate::three_part_oneshot::admit(&unknown, false).unwrap_err().contains("_notAField"));
    let mut down = c.clone();
    down.opts.insert("_down".into(), serde_json::json!({"loopAnim": "x"}));
    assert!(crate::three_part_oneshot::admit(&down, false).is_err());
    // Presentation-only variants stay admitted (animator speed / bundle choice).
    let mut visual = c.clone();
    for (k, v) in [("_overrideDownAnimation", 1), ("_onlyPlayBeginAnimWhenFirstAttack", 1), ("_fixAnimWhenCooldownSlow", 0)] {
        visual.opts.insert(k.into(), v.into());
    }
    assert_eq!(crate::three_part_oneshot::admit(&visual, false), Ok(()));
}

#[test]
// TEXT trap_258_rgcssm SwitchAnimation "转化期间无敌": the cast lasts the
// ability's own FIXED_TIME cooldown (2 s, `_animKey` empty -> no clip,
// AbstractAnimatedAbility.UpdatePlaybackSpeed f91530), pre-delay 0; the
// three-part chain (Transform 1 s + B_Start 1 s at ratio 1) only fills it
// visually and never lengthens or shortens it.
fn switch_animation_timing_is_the_owner_cooldown_not_the_clips() {
    let p = source();
    let plan = crate::predefined_animated::compile(&p, PATH, &|_| None).expect("SwitchAnimation compiles");
    assert_eq!((plan.time_mode, plan.clip, plan.pre_delay, plan.cooldown), (2, None, 0.0, 2.0));
    assert!(matches!(plan.behaviours.as_slice(), [
        crate::common_ability::Behaviour::ToOwner { event: 3, once: false, .. },
        crate::common_ability::Behaviour::During { .. },
    ]), "{:?}", plan.behaviours);
    let (duration, pre) = plan.times(Fp::ZERO, Fp::ONE, Fp::ONE).unwrap();
    assert_eq!((duration, pre), (Fp::from_int(2), Fp::ZERO));
    // InitAnimation arithmetic on the authored scales (min -1, max 1).
    assert_eq!(chain(2.0, Some(1.0), None, Some(1.0), -1.0, 1.0), (1.0, 2.0));
    assert_eq!(chain(4.0, Some(1.0), None, Some(1.0), -1.0, 1.0), (1.0, 2.0), "max scale caps the slow-down");
    assert_eq!(chain(1.0, Some(1.0), None, Some(1.0), -1.0, 1.0), (0.5, 1.0));
    assert_eq!(chain(1.0, Some(1.0), None, Some(1.0), 0.8, -1.0), (0.8, 1.6), "min scale raises the ratio");
    // Real authored clips (local bindings only).
    let path = std::env::var_os("AK_BINDINGS_DIR").map(std::path::PathBuf::from).unwrap_or_default().join("spine-clips.json");
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    let units = &doc["units"];
    let c = three(&p);
    let (b, o, e) = (clip(units, KEY, c.opt_str("_beginAnim")), clip(units, KEY, c.opt_str("_oneshotAnim")), clip(units, KEY, c.opt_str("_endAnim")));
    assert_eq!((b, o, e), (Some(1.0), None, Some(1.0)), "A_Transform / (none) / B_Start");
    let (ratio, total) = chain(plan.cooldown, b, o, e, c.opt_f64("_minAnimScale") as f32, c.opt_f64("_maxAnimScale") as f32);
    assert_eq!(ratio, 1.0);
    assert!(Fp::from_data(total as f64) <= duration, "the visual chain ends within the cast");
}

fn level() -> Option<B> {
    let d = crate::c10e_tests::data()?;
    let s = crate::c10e_tests::snap("rogue_5", "ro5_b_7", &serde_json::json!(LEVEL));
    Some(Battle::new(d, &s, NullSink, false).unwrap())
}

fn bad(s: &str) -> bool { s.contains(KEY) || s.contains("ThreePartOneshotAnimation") }

fn owners(b: &B) -> Vec<Uid> {
    b.world.unit_meta.iter().enumerate().filter(|(_, m)| m.id == KEY).map(|(i, _)| i as Uid).collect()
}

fn mode(b: &B, u: Uid) -> u8 { b.world.comp[u as usize].as_ref().expect("device component state").mode }

fn invincible(b: &B, u: Uid) -> bool { b.world.abnormal[u as usize] & crate::buff::ABN_INVINCIBLE != 0 }

#[test]
// ro5_b_7: the three predefined 古雕伥 are created (no PredefinedToken
// refusal) and each carries the compiled SwitchAnimation common cast.
fn ro5_b_7_creates_every_rgcssm_without_refusal() {
    let Some(b) = level() else { return };
    assert!(!b.level.load_refusals.iter().any(|(_, k)| bad(k)), "{:?}", b.level.load_refusals);
    assert!(!b.refused.iter().any(|(_, s)| bad(s)), "{:?}", b.refused);
    let insts: Vec<_> = b.level.predefined.iter().filter(|p| p.key == KEY).collect();
    assert_eq!(insts.len(), 3);
    for p in &insts { assert!(p.creation_refusal.is_none(), "{}: {:?}", p.alias, p.creation_refusal); }
    let us = owners(&b);
    assert_eq!(us.len(), 3, "{:?}", b.refused);
    for &u in &us {
        assert_eq!(mode(&b, u), 0);
        let t = b.comp_tpl(u).expect("compiled device abilities");
        let i = (0..b.comp_n(t)).find(|&i| b.comp_ability(t, i).alias == "SwitchAnimation").expect("SwitchAnimation attached");
        assert!(matches!(&b.comp_ability(t, i).kind, crate::component::CKind::CommonAnimated { plan } if plan.cooldown == 2.0 && plan.clip.is_none()));
    }
}

#[test]
// TEXT 古雕伥 SwitchAnimation "转化期间无敌", then the device switches to its
// summoning mode M1 at cast end (BuffToOwner event 3 -> switch_mode_no_restore
// mode=1); M1's TriggerSummon talent then casts Summon and spawns an enemy.
// The cast is driven exactly as enemy_dyjsww_t[switch_rgcssm] does
// (TriggerAbility `_castDirectly` -> comp_trigger_ability).
fn ro5_b_7_switch_animation_casts_two_seconds_then_switches_and_summons() {
    let Some(mut b) = level() else { return };
    for w in &mut b.level.waves { w.pre_delay = Fp::from_int(10000); }
    b.sched = crate::systems::scheduler::Scheduler::new(&b.level, &[], &mut crate::rng::LegacyRandom::new(1));
    let u = owners(&b)[0];
    let others: Vec<Uid> = owners(&b)[1..].to_vec();
    assert!(b.comp_trigger_ability(u, "SwitchAnimation"), "{:?}", b.refused);
    let cast = b.common_casts.iter().rev().find(|c| c.owner == u && c.live).expect("live SwitchAnimation cast");
    assert_eq!(cast.duration, Fp::from_int(2));
    assert!(invincible(&b, u), "BuffDuringCastingFixed [flag] (abnormal 5) applies at cast start");
    // 1.8 s: still casting, still Default mode.
    for _ in 0..54 { b.outcome = None; b.tick(); }
    assert_eq!(mode(&b, u), 0, "{:?}", b.refused);
    assert!(invincible(&b, u));
    // 2.3 s: the cast has finished; the During Buff is gone; event 3 switched the mode.
    for _ in 0..15 { b.outcome = None; b.tick(); }
    assert!(!invincible(&b, u), "{:?}", b.refused);
    assert_eq!(mode(&b, u), 1, "{:?}", b.refused);
    for &o in &others { assert_eq!(mode(&b, o), 0, "an untriggered device keeps its Default mode"); }
    assert!(!b.refused.iter().any(|(_, s)| bad(s)), "{:?}", b.refused);
    // M1: TriggerSummon (talent interval <= 30 s) casts Summon (BuffToOwner
    // event 4 -> trap_rgdysm_summon) and spawns attack@enemy_key.
    let mut summoned = false;
    for _ in 0..(45 * 30) {
        b.outcome = None; b.tick();
        if !b.live_enemies.is_empty() { summoned = true; break; }
    }
    let t = b.comp_tpl(u).expect("compiled device abilities");
    assert!(b.common_casts.iter().any(|c| c.owner == u && b.comp_ability(t, c.ability as usize).alias == "Summon"),
        "M1 Summon must cast: {:?}", b.refused);
    assert!(summoned, "M1 Summon must spawn an enemy: {:?}", b.refused);
    assert!(!b.refused.iter().any(|(_, s)| bad(s) || s.contains("trap_rgdysm")), "{:?}", b.refused);
}
