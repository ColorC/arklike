//! Gameplay time inputs, not an animator or presentation receiver.
//! PC2.7.91 AbstractAnimatedAbility DoAttach f90640, cooldown f91d60,
//! UpdatePlaybackSpeed f91530, OnSlowDownChanged f913c0.
use crate::{attack_timing::Timing, fp::Fp};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Deserialize)]
struct Source {
    class: String, category: String, time_mode: Option<i64>,
    affected: Option<i64>, wait_event: Option<i64>, max_scale: Option<f32>,
    pre_delay: Option<f32>, original_key: Option<String>,
    // A6 g9d: serialized `_cooldown` (float). get_cooldown f91d60 returns
    // FP(`_cooldown`) for `_timeMode` 2; absent in older catalogues.
    #[serde(default)] cooldown: Option<f32>,
    select_timing: Option<i64>, interrupt_target: Option<i64>,
    refused: Option<String>, modes: Vec<Mode>,
}
#[derive(Deserialize)]
struct Mode { key: Option<String>, refused: Option<String>, clips: BTreeMap<String, Clip> }
#[derive(Deserialize, PartialEq)]
struct Clip { clip: Option<f32>, event: Option<f32>, events: Vec<f32>, speed: Option<f32> }
#[derive(Deserialize)]
struct File { abilities: BTreeMap<String, Source> }
fn sources() -> &'static File {
    static D: OnceLock<File> = OnceLock::new();
    D.get_or_init(|| serde_json::from_str(crate::rule_data_str!("enemy_slot_clocks.json"))
        .expect("original gameplay timing inputs"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Clock {
    pub time_mode: u8, pub clip: Option<f32>, event: Option<f32>,
    pre: f32, max: f32, affected: bool, wait_event: bool, authored_speed: f32,
    /// A6 g9d: serialized `_cooldown`, read only for `_timeMode` 2.
    serialized_cooldown: Option<f32>,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Values { pub cooldown: Fp, pub duration: Fp, pub pre_delay: Fp, pub event_speed:f32 }

/// Current candidate admits ordinary enemy slot receivers only. Groups,
/// skills, characters and special subclasses retain their existing refusals.
/// A static hook mapping is an input lookup, never an animation object.
pub(crate) fn for_slot(path: &str, class: &str, mode: usize) -> Result<Option<Clock>, String> {
    let reference = format!("{path}#{class}");
    let Some(s) = sources().abilities.get(&reference) else { return Ok(None); };
    if s.category != "enemies" { return Ok(None); }
    // This adapter owns only Standard single-spell receiver clocks.
    // Multi-spell and special classes keep their existing dedicated cast
    // programs and validation; attaching a mode must not reject an unused
    // receiver because this adapter does not own its coroutine.
    if !matches!(s.class.as_str(), "RangedAttack" | "MeleeAttack" | "AnimatedActionToOwnerAbility" | "EmptyAnimatedAbility") {
        return Ok(None);
    }
    let m = s.modes.get(mode).ok_or_else(|| format!("{reference}: attached mode {mode} time input absent"))?;
    // Preserve the current path for ordinary mode0 without a changed key.
    // In particular, do not claim every native subclass has this clock.
    // A6 g9d: `_timeMode` 2 (get_needSpecifiedCooldown f92190 L41) is its
    // own clock whatever the key -- get_cooldown f91d60 L97-102 returns
    // FP(`_cooldown`), not the owner's attack time -- so it is hosted here
    // like `_timeMode` 1. `_timeMode` 3 (DoAttach f90640 L59-64 reads the
    // ability blackboard `_cooldownKey`) keeps its previous status.
    if !matches!(s.time_mode, Some(1 | 2)) && m.key == s.original_key { return Ok(None); }
    if !matches!(s.time_mode, Some(0 | 1 | 2)) { return Err(format!("{reference}: timing mode not hosted")); }
    if s.time_mode == Some(2) && s.cooldown.is_none() { return Err(format!("{reference}: original _cooldown absent")); }
    if let Some(e) = s.refused.as_ref().or(m.refused.as_ref()) { return Err(format!("{reference}: {e}")); }
    if s.interrupt_target != Some(0) || !matches!(s.select_timing, Some(0 | 1)) {
        return Err(format!("{reference}: original target timing/interrupt branch unsupported"));
    }
    let c = m.clips.get("main").or_else(|| m.clips.get("front"))
        .ok_or_else(|| format!("{reference}: original clip/event input missing"))?;
    if m.clips.values().any(|v| v != c) { return Err(format!("{reference}: attached body-facing time input required")); }
    // Single-spell Standard consumes its first OnAttack only.
    let flag = |v: Option<i64>, name| match v {Some(0)=>Ok(false),Some(1)=>Ok(true),_=>Err(format!("{reference}: {name} source absent"))};
    Ok(Some(Clock { time_mode:s.time_mode.unwrap() as u8, clip:c.clip,
        event:c.event, pre:s.pre_delay.ok_or("original preDelay absent")?,
        max:s.max_scale.ok_or("original maxAnimScale absent")?,
        affected:flag(s.affected,"affectedBySlowDown")?, wait_event:flag(s.wait_event,"waitForAttackEvent")?,
        authored_speed:if c.clip.is_some() {c.speed.ok_or("authored clip speed absent")?}else{1.0},
        serialized_cooldown:s.cooldown }))
}

/// Sequence children use the same native AbstractAnimatedAbility clock as
/// slots. Resolve the actual attached mode's hook, including EmptyAnimator's
/// proven lookup failure; never select a synthetic default clip.
pub(crate) fn for_sequence(path:&str,class:&str,mode:usize)->Result<Option<Clock>,String> {
    if !matches!(class,"MeleeAttack"|"RangedAttack"|"MultiMeleeAttack"|"MultiRangedAttack"|"AnimatedActionToOwnerAbility"|"AnimatedActionToTargetAbility"|"EmptyAnimatedAbility") {return Ok(None);}
    let reference=format!("{path}#{class}");
    let source=sources().abilities.get(&reference).ok_or_else(||format!("{reference}: native Sequence timing source absent"))?;
    if !matches!(source.time_mode,Some(0|1)) {return Ok(None);}
    if let Some(why)=&source.refused {return Err(format!("{reference}: {why}"));}
    let m=source.modes.get(mode).ok_or_else(||format!("{reference}: attached mode {mode} timing absent"))?;
    if let Some(why)=&m.refused {return Err(format!("{reference}: {why}"));}
    let clip=m.clips.get("main").or_else(||m.clips.get("front")).ok_or("native Sequence clip input absent")?;
    if m.clips.values().any(|v|v!=clip) {return Err(format!("{reference}: native Sequence facing clip Host pending"));}
    let flag=|value:Option<i64>,name:&str|match value {Some(0)=>Ok(false),Some(1)=>Ok(true),_=>Err(format!("{reference}: {name} missing"))};
    Ok(Some(Clock{time_mode:source.time_mode.unwrap() as u8,clip:clip.clip,event:clip.event,
        pre:source.pre_delay.ok_or("native Sequence preDelay absent")?,max:source.max_scale.ok_or("native Sequence maxAnimScale absent")?,
        affected:flag(source.affected,"affectedBySlowDown")?,wait_event:flag(source.wait_event,"waitForAttackEvent")?,
        authored_speed:if clip.clip.is_some(){clip.speed.ok_or("native Sequence authored clip speed absent")?}else{1.0},
        serialized_cooldown:source.cooldown}))
}

impl Clock {
    pub(crate) fn fixed(self) -> bool { self.time_mode == 1 }
    /// A6 g9d: the PeriodicTimer period is the ability's own get_cooldown,
    /// not the owner's attack time (OnAttackTimeChanged f90d80 L51-62
    /// re-periods the timer for `_timeMode` 0 only). Unlike `fixed`,
    /// `_timeMode` 2 is not re-periodded by OnSlowDownChanged f913c0 L53-65.
    pub(crate) fn own_period(self) -> bool { matches!(self.time_mode, 1 | 2) }
    pub(crate) fn waits_event(self) -> bool { self.wait_event }
    pub(crate) fn affected(self) -> bool { self.affected }
    pub(crate) fn event(self) -> Option<f32> { self.event }
    pub(crate) fn cooldown(self, owner_attack_time: Fp, slow: Fp, anim: Fp) -> Result<Fp,String> {
        match self.time_mode {
            0 => return Ok(owner_attack_time),
            // A6 g9d: get_cooldown f91d60 L97-102 -- FP.op_Implicit(`_cooldown`)
            // with no slow-down branch (that is `_timeMode` 1, L57-87);
            // DoAttach f90640 L50-64 rewrites `_cooldown` only for modes 1 and 3.
            2 => return self.serialized_cooldown.map(Fp::from_f32).ok_or_else(|| "original _cooldown absent".to_string()),
            1 => {}
            m => return Err(format!("timing mode {m} not hosted")),
        }
        // DoAttach writes the known native lookup-failure out0 as well.
        // An unavailable asset was rejected before reaching this operation.
        let mut value=self.clip.unwrap_or(0.0);
        if self.affected && slow != Fp::ONE {
            let a=anim.as_f32();
            if !a.is_finite() || a<=0.0 {return Err("native animSlowDown conversion unavailable".into());}
            value/=a;
        }
        Ok(Fp::from_f32(value))
    }
    pub(crate) fn values(self, owner_attack_time:Fp, slow:Fp, anim:Fp) -> Result<Values,String> {
        let cooldown=self.cooldown(owner_attack_time,slow,anim)?;
        let affected=self.affected && slow!=Fp::ONE;
        let a=anim.as_f32();
        if affected && (!a.is_finite() || a<=0.0) {return Err("native animSlowDown conversion unavailable".into());}
        let mut duration=cooldown;
        let mut scale=1.0_f32;
        let mut spine_speed=self.authored_speed;
        if let Some(mut clip)=self.clip {
            if !clip.is_finite() || clip<0.0 {return Err("original clip duration invalid".into());}
            if affected && self.fixed() {clip/=a;spine_speed=a*spine_speed;}
            scale=cooldown.as_f32()/clip;
            if scale<=0.1 {scale=0.1;}
            if self.max>=0.0 {
                let cap=if affected {(self.max/a).min(2.5)}else{self.max};
                if cap<=scale {scale=cap;}
            }
            duration=Fp::from_f32(clip*scale);
        }
        // Standard.DoUpdatePlaybackSpeed5fd1b0 clamps the final raw speed.
        // The catalogue event has already been divided by authored speed.
        let playback=((1.0/scale)*spine_speed).clamp(0.01,100.0);
        let event_speed=playback/self.authored_speed;
        let pre_delay=if self.wait_event {
            self.event.map(|v|Fp::from_f32(v/event_speed).min(duration)).unwrap_or(duration)
        }else{Fp::from_f32(self.pre*scale).min(duration)};
        Ok(Values{cooldown,duration,pre_delay,event_speed})
    }
    pub(crate) fn bind(self, mut record:crate::attack_timing::Rec) -> Result<Timing,String> {
        // Only remove the producer refusal actually implemented here.
        if record.refused.as_deref()==Some("_timeMode 1") {record.refused=None;}
        record.clip=self.clip.map(f64::from);record.event=self.event.map(f64::from);
        record.back=None;record.back_spells=None;
        crate::attack_timing::compile_enemy(Some(&record))
    }
}

/// PeriodicTimer.ResetButKeepProgress1e4ae20, preserving FP operation order.
pub(crate) fn reset_progress(timer:&mut crate::world::PeriodicTimer, period:Fp) {
    let progress=if timer.period==Fp::ZERO {Fp::ONE}
        else {(Fp::ONE-timer.remaining.div(timer.period)).clamp(Fp::ZERO,Fp::ONE)};
    timer.remaining=period-progress.clamp(Fp::ZERO,Fp::ONE).mul(period);
    timer.period=period;
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn r1_rope_empty_animated_uses_inherited_fixed_clock() {
        // EmptyAnimatedAbility changes event actions, not the inherited
        // AbstractAnimatedAbility cooldown/pre/post clock (PC f47a20/f47a90).
        for mode in 0..3 {
            let c=for_slot("enemy_1412_mmjump/Modes/Default/Body/RopeTriggerAbility","EmptyAnimatedAbility",mode).unwrap().unwrap();
            let v=c.values(Fp::from_int(99),Fp::ONE,Fp::ONE).unwrap();
            assert_eq!(v.cooldown,Fp::from_f32(0.5333333611488342));
            assert_eq!(v.duration,v.cooldown);
            assert_eq!(v.pre_delay,Fp::ZERO);
        }
    }
    #[test]
    fn r1_special_multispell_receiver_retains_its_own_program() {
        // Its source has a native multi-event coroutine. It must not be
        // rejected during attachment or bound to a single-spell clock.
        assert!(for_slot("enemy_1255_lybgpa/Skill/Punch/PunchMain/KeepPunch","MultiMeleeAttack",0).unwrap().is_none());
    }
    #[test]
    fn merrpg_uses_source_clip_for_cooldown_and_first_event_for_spell() {
        for key in ["enemy_1143_merrpg","enemy_1143_merrpg_2"] {
            let c=for_slot(&format!("{key}/Modes/Default/Body/Combat"),"RangedAttack",0).unwrap().unwrap();
            let a=c.values(Fp::from_int(99),Fp::ONE,Fp::ONE).unwrap();
            assert_eq!(a.cooldown,Fp::from_f32(1.7666666507720947));
            assert_eq!(a.duration,a.cooldown);assert_eq!(a.pre_delay,Fp::from_f32(0.5));
            let b=c.values(Fp::ONE,Fp::from_f32(0.5),Fp::from_f32(0.5)).unwrap();
            assert_eq!(b.cooldown,Fp::from_f32(1.7666666507720947_f32/0.5));
            assert_eq!(b.pre_delay,Fp::ONE);
        }
    }
    #[test]
    fn melee_hook_changes_only_clip_event_not_owner_cooldown() {
        let c=for_slot("enemy_1143_merrpg/Modes/Melee/Body/Combat","MeleeAttack",1).unwrap().unwrap();
        let v=c.values(Fp::from_int(3),Fp::ONE,Fp::ONE).unwrap();
        assert_eq!(v.cooldown,Fp::from_int(3));
        // The authored maxAnimScale=1 caps the one-second Attack_2 clip.
        // Owner cooldown remains three seconds; its OnAttack stays at0.4s.
        assert_eq!(v.duration,Fp::ONE);
        assert_eq!(v.pre_delay,Fp::from_f32(0.4000000059604645));
    }
    #[test]
    fn keep_progress_retains_fraction_not_elapsed_seconds() {
        let mut t=crate::world::PeriodicTimer{period:Fp::from_int(2),remaining:Fp::ONE};
        reset_progress(&mut t,Fp::from_int(4));assert_eq!(t.remaining,Fp::from_int(2));
    }
    #[test]
    fn a6_g9d_fixed_time_slot_uses_the_serialized_cooldown_without_a_clip() {
        // enemy_2130_dyswrd RangedAttack (`_attack` = `_combat`): `_timeMode`
        // 2, `_cooldown` 0.0, `_animKey` "" (GetAnimationTime fails: no clip),
        // `_waitForAttackEvent` 1, `_preDelay` 0, `_maxAnimScale` -1,
        // `_affectedBySlowDown` 0 (bindings enemies.json). get_cooldown
        // f91d60 L97-102 = FP(0); UpdatePlaybackSpeed f91530 L68 keeps
        // m_attackTime = 0 and m_preDelay = m_attackTime (L158-173): the hit
        // point is the cast end; the period is the ability's own, not the
        // owner's 5 s attack time.
        let c=for_slot("enemy_2130_dyswrd/Modes/Default/Body/Attack","RangedAttack",0).unwrap()
            .expect("`_timeMode` 2 slot hosted by the native clock");
        assert_eq!(c.time_mode,2);
        assert!(c.clip.is_none() && c.event().is_none() && c.waits_event());
        assert!(c.own_period() && !c.fixed(),"own period, no OnSlowDownChanged re-period");
        let v=c.values(Fp::from_int(5),Fp::ONE,Fp::ONE).unwrap();
        assert_eq!((v.cooldown,v.duration,v.pre_delay),(Fp::ZERO,Fp::ZERO,Fp::ZERO));
        // DieMode (index 1) attaches the same object with the same inputs.
        assert_eq!(for_slot("enemy_2130_dyswrd/Modes/Default/Body/Attack","RangedAttack",1).unwrap(),Some(c));
        // A nonzero `_cooldown` is the cast length of a clip-less slot:
        // enemy_15031_dqhlti `_cooldown` 0.05, `_waitForAttackEvent` 0 ->
        // m_preDelay = min(m_attackTime, `_preDelay` 0 x scale 1) = 0.
        let d=for_slot("enemy_15031_dqhlti/Modes/M1/Body/Combat","AnimatedActionToOwnerAbility",0).unwrap().unwrap();
        let v=d.values(Fp::from_int(3),Fp::ONE,Fp::ONE).unwrap();
        assert_eq!(v.cooldown,Fp::from_f32(0.05000000074505806_f32));
        assert_eq!(v.duration,v.cooldown);
        assert_eq!(v.pre_delay,Fp::ZERO);
        // `_timeMode` 3 (DoAttach f90640 L59-64 blackboard `_cooldownKey`)
        // keeps its previous status: no clock for an unchanged key.
        assert!(for_slot("enemy_1575_xdmon/Modes/P2_Lock/Body/Attack","RangedAttack",2).unwrap().is_none());
    }
}
