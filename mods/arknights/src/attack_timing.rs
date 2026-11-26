//! C17: normal-attack cast timing -- the hit point (pre-delay), the cast end
//! and the escape time of an AbstractAnimatedAbility attack slot
//! (`data/attack_timing.json`, `tools/extract_attack_timing.py` over the
//! bindings and `spine-clips.json`).
//!
//! Native reading (rule-spec loaded-c):
//! * `AbstractAnimatedAbility.UpdatePlaybackSpeed`: m_attackTime
//!   (+0x1b0) = clip x scale, m_animScale (+0x1b8) = scale =
//!   max(cooldown / clip, 0.1), then min(scale, `_maxAnimScale`) when that is
//!   >= 0 (cooldown = `get_cooldown` = the owner's attack time for
//!   `_timeMode` 0); m_preDelay (+0x1a8) = m_attackTime with
//!   `_waitForAttackEvent`, else min(m_attackTime, `_preDelay` (+0x188) x
//!   scale); the clip plays at speed m_spineAnimSpeed / scale.
//! * `AbilityStandard._DoCast` d__85: OnEvent(2), yield
//!   OnWaitForPreDelay; then `OnSpellStart` (targets invalid ->
//!   FinishIfNot(2), no spell), the spell, OnEvent(5), yield
//!   OnWaitForPostDelay, Finish.
//! * `EasyToStartAbility.OnWaitForPreDelay` d__16: m_realStartTime
//!   (+0x130) = fixedPlayTime; `_waitForAttackEvent` -> WaitForNextEvent(19,
//!   m_cachedDuration) (d__15: until the animation's attack event
//!   or the cast duration), else WaitForSeconds(m_preDelay).
//! * `OnWaitForPostDelay` d__17 with `get_postDelay` =
//!   max(0, m_cachedDuration - (fixedPlayTime - m_realStartTime)): the cast
//!   ends m_attackTime after it started.
//!
//! * No clip (`Unit.GetAnimationTime` false: no animator, or the
//!   animator's key lookup fails): the scaling is skipped -- m_attackTime =
//!   the cooldown, scale 1, m_preDelay = the cooldown or min(cooldown,
//!   `_preDelay`).
//!
//! * ThreePartOneshotAnimation (InitAnimation, DoPlayAnimation
//!   d__21 ): an empty ability `_animKey` plus this behaviour --
//!   begin (first attack of a state entry only, with
//!   `_onlyPlayBeginAnimWhenFirstAttack`; AttackState / CombatState.OnEnter
//!   cast with firstAttack true), oneshot, end, each at speed 1 / ratio,
//!   ratio = cooldown / (t_begin + t_oneshot + t_end), at least
//!   `_minAnimScale` / at most `_maxAnimScale` when >= 0; the cast (cooldown
//!   long, no ability clip) waits for that chain's attack event.
//!   `_overrideDownAnimation` (C17 #3; `_GetAnimBundle`,
//!   `_CheckDownAttack` ): a down attack plays the `_down` bundle
//!   -- with `_faceToTarget` by Entity.faceDirection == DOWN (2),
//!   otherwise by Entity.direction == DOWN. `compile_directions`
//!   accepts the independent logical sources; a face-only caller cannot
//!   supply the body's direction when the bundles differ.
//!
//! * NoPreOneshotAnimation (C17 #2; UpdatePlaybackSpeed,
//!   DoPlayAnimation d__10 ): an empty ability `_animKey` plus
//!   this behaviour -- `_animWithPre` on the first attack of a state entry,
//!   else `_animNoPre`, at speed 1 / ratio, ratio = cooldown / t,
//!   `_maxAnimScale` instead when that is >= 0 and <= the ratio; the cast
//!   (cooldown long) waits for that clip's attack event (a name whose
//!   GetAnimationTime fails plays nothing: the cast end).
//!
//! * C18 multi-spell (`2`): `_DoCast` d__85 loops -- after
//!   each spell `CheckAnotherSpell(spellCnt)` (virtual hook) true -> yield
//!   `OnWaitForTriggerDelta` (virtual hook), check the targets again
//!   (`OnSpellStart`) and spell again; false -> OnEvent(5), the post-delay.
//!   A single-spell class (MeleeAttack / RangedAttack / heals;
//!   AbilityStandard.CheckAnotherSpell reads nothing: false)
//!   waits for the clip's first attack event only (later events do nothing); a
//!   MultiMeleeAttack (CheckAnotherSpell: spellCnt <=
//!   `_additionalTimes`; `_waitAttackEventForAllAttacks` binds a
//!   MultiEventListener to event 19, OnCastStart ) spells on the
//!   k-th OnAttack event (`spells`: the events of spells 2..n, scaled like
//!   the first) -- OnWaitForTriggerDelta d__38: with
//!   `_waitAttackEventForAllAttacks` the MultiEventListener's next attack
//!   event (timeout m_cachedDuration), then ConsumeNext; else
//!   WaitForFixedSeconds(`_triggerDelta` x m_animScale) (refused here). The other
//!   multi-spell classes refuse (`refused`). Off: a clip with more than one
//!   OnAttack event refuses (`events`). Enemies: a MultiMeleeAttack slot
//!   with later spells refuses (`compile_enemy`; C8 strikes the additional
//!   hits in one frame).
//!
//! 假设： the attack event of the playing clip is the clip's first
//! `OnAttack` event reached at (event time x scale) seconds. Clip and event
//! times already include the authored animator speed, counted
//! down in the unit's ability slot like the cast length;
//! a clip without an `OnAttack` event waits the full duration. An operator
//! facing UP plays its back skeleton (`back`), else the front one.

use crate::fp::Fp;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Debug, Deserialize)]
pub struct Rec {
    pub class: String,
    pub anim_key: String,
    pub wait_event: bool,
    pub pre_delay: f64,
    pub escape_time: f64,
    pub max_anim_scale: f64,
    pub time_mode: i64,
    pub select_timing: i64,
    pub clip: Option<f64>,
    pub event: Option<f64>,
    pub refused: Option<String>,
    /// The back skeleton's clip / event when they differ from the front's.
    #[serde(default)]
    pub back: Option<BackRec>,
    /// C17 ThreePartOneshotAnimation playback (see the module doc).
    #[serde(default)]
    pub three: Option<ThreeRec>,
    /// C17 #2 NoPreOneshotAnimation playback (see the module doc).
    #[serde(default)]
    pub nopre: Option<NoPreRec>,
    /// C18: the clip's OnAttack event count when more than one (0 / 1:
    /// absent).
    #[serde(default)]
    pub events: u32,
    /// C18 MultiMeleeAttack: the OnAttack events of spells 2..n (front).
    #[serde(default)]
    pub spells: Vec<f64>,
    /// C18: as `spells`, the back skeleton's when it differs.
    #[serde(default)]
    pub back_spells: Option<Vec<f64>>,
    /// P3 D19 MultiMeleeAttack `_splitDamage`: the spell count k the attack
    /// is split into (0: not split). DoApplyActionsOnTarget runs
    /// every spell through the ability's MeleeModifierSplitter (OnStart at
    /// OnCastStart ), so each spell carries 1/k of the attack.
    #[serde(default)]
    pub split: u32,
    /// Review round 1 (F1): the slot is an AbilityRandomGroup /
    /// AbilitySelectableGroup; this record is its `chosen` child's.
    #[serde(default)]
    pub group: Option<GroupRec>,
    /// A7: UberAnimationEffectEmitter animation variants (operators;
    /// tools/extract_attack_timing.py `uber_variants`).
    #[serde(default)]
    pub uber: Option<UberRec>,
    /// P3 mystic: a MultiChargeRangedAttack's charge action clip
    /// (`_chargeAnimKey`, GetAnimKey f5f7e0; tools/extract_attack_timing.py).
    #[serde(default)]
    pub charge: Option<ChargeRec>,
}

/// The charge action's clip and its OnAttack event (OnCastOnTarget f5fbb0
/// charges the group there).
#[derive(Clone, Debug, Deserialize)]
pub struct ChargeRec {
    pub anim_key: String,
    pub clip: f64,
    pub event: f64,
    #[serde(default)]
    pub back: Option<BackRec>,
}

impl Rec {
    /// The record the charge action casts with: the slot's own fields with
    /// the charge clip (MultiChargeRangedAttack.GetAnimKey f5f7e0).
    pub fn charge_cast(&self) -> Option<Rec> {
        let c = self.charge.as_ref()?;
        let mut r = self.clone();
        r.anim_key = c.anim_key.clone();
        r.clip = Some(c.clip);
        r.event = Some(c.event);
        r.back = c.back.clone();
        r.events = 0;
        r.spells.clear();
        r.back_spells = None;
        r.split = 0;
        r.three = None;
        r.nopre = None;
        r.group = None;
        r.uber = None;
        r.charge = None;
        Some(r)
    }
}

/// A7: UberAnimationEffectEmitter.OnCastStart replaces the
/// playing `_sourceAnimKey` clip per cast: `_loopType` 0 cycles the variants
/// from the first (m_currentIndex starts at -1, ctor ), 1 picks
/// BattleController.randomImp Range(0, count). Each record is the ability's
/// own record with that variant's clip. 假设： the variant plays at the
/// speed computed from its own clip (the original keeps the source clip's
/// animScale), and the event-0 index reset (OnEvent ) is not
/// modelled: the index persists for the unit's life.
#[derive(Clone, Debug, Deserialize)]
pub struct UberRec {
    pub loop_type: i64,
    pub recs: Vec<Rec>,
}

impl UberRec {
    /// The variant index after `last` (None: the first cast).
    pub fn next(&self, last: Option<usize>, roll: impl FnOnce(usize) -> usize) -> usize {
        let n = self.recs.len().max(1);
        if self.loop_type == 0 { last.map_or(0, |l| (l + 1) % n) } else { roll(n) }
    }
}

/// Review round 1 (F1): a group attack slot (tools/extract_attack_timing.py
/// `group_record`). AbilityRandomGroup._GetAbilityInternal picks
/// the child per cast: `_selectMethod` 1 sequential (index +0x170 =
/// (index + 1) mod count, Reset sets 0, so the first cast takes
/// child 1), 0 random -- _SelectAbilityForRandom
/// (BattleController.randomImp Range(0, count)) or, with
/// `_diffFromLastOneIfNotFirst`, _SelectAbilityDifferentFromLastOne
///  (firstAttack clears the last pick; a uniform pick among the
/// children other than the last one 假设：). The other selections
/// (configurable probability, all-at-least-once, AbilitySelectableGroup
/// trigger order) require their real selection/cast Hosts; the normal
/// operator adapter refuses them instead of executing `chosen`.
#[derive(Clone, Debug, Deserialize)]
pub struct GroupRec {
    pub class: String,
    pub select: String,
    pub children: usize,
    pub chosen: usize,
    /// Every child compiles to the same timing.
    pub aligned: bool,
    /// The children's own records (absent: only `chosen` is known).
    #[serde(default)]
    pub recs: Vec<Rec>,
    ///  L49-73: exact child receiver, not the parent group's path.
    #[serde(default)]
    pub references: Vec<Option<String>>,
    /// Serialized child gameplay fields agree; timing equality alone is not
    /// a proof that a single normal-attack payload represents every child.
    #[serde(default)]
    pub shared_cast_data: bool,
}

impl GroupRec {
    /// The selections M1 performs per cast (the others keep `chosen`).
    pub fn runtime_select(&self) -> bool {
        self.recs.len() == self.children && matches!(self.select.as_str(), "random" | "random_diff_from_last" | "sequential")
    }
}

/// C18: at most this many spells after the first (the extractor refuses
/// more).
pub const MAX_SPELLS: usize = 7;

#[derive(Clone, Debug, Deserialize)]
pub struct NoPreRec {
    pub front: NoPreSet,
    #[serde(default)]
    pub back: Option<NoPreSet>,
    pub max_scale: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct NoPreSet {
    pub with_pre: Option<f64>,
    pub with_pre_event: Option<f64>,
    pub no_pre: Option<f64>,
    pub no_pre_event: Option<f64>,
}

/// Compiled NoPreOneshotAnimation playback: (clip, its attack event) of
/// the first-attack and the later-attack animation (None: not played).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoPre {
    pub with_pre: Option<(Fp, Option<Fp>)>,
    pub no_pre: Option<(Fp, Option<Fp>)>,
    pub max_scale: Fp,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ThreeRec {
    pub front: ThreeSet,
    #[serde(default)]
    pub back: Option<ThreeSet>,
    pub min_scale: f64,
    pub max_scale: f64,
    pub begin_first_only: bool,
    /// C17 #3 `_overrideDownAnimation`: the `_down` bundle (front skeleton).
    #[serde(default)]
    pub down: Option<ThreeSet>,
    #[serde(default)]
    pub down_face_to_target: bool,
    /// C18 MultiMeleeAttack with ThreePart playback: the OnAttack events of
    /// spells 2..k as (part 0 begin / 1 oneshot / 2 end, time in it), front
    /// skeleton (tools/extract_attack_timing.py `three_part`).
    #[serde(default)]
    pub spells: Vec<(u8, f64)>,
    /// As `spells`, the back skeleton's when it differs.
    #[serde(default)]
    pub back_spells: Option<Vec<(u8, f64)>>,
    /// As `spells`, the `_down` bundle's.
    #[serde(default)]
    pub down_spells: Option<Vec<(u8, f64)>>,
    /// Review round 1 (F1): `_fixAnimWhenCooldownSlow` (+0x38).
    /// `ThreePartOneshotAnimation.UpdatePlaybackSpeed` returns the
    /// InitAnimation speed either way, so the cast-start timing is
    /// unchanged; with the flag a call while casting whose new m_animSpeed
    /// (+0x68) is below the old one re-speeds the playing clip (owner vslot
    /// 0x7c0). [STUB ] M1 fixes every cast's timing at its start
    /// (no mid-cast UpdatePlaybackSpeed for any slot), so the mid-cast
    /// re-speed is not applied 假设：.
    #[serde(default)]
    pub fix_anim_when_cooldown_slow: bool,
    /// The Spine clip each part plays (begin / oneshot / end; None: not
    /// played), for the BoneFollower muzzle pose at the strike
    /// (data/mount_points.json `muzzle_anim`).
    #[serde(default)]
    pub anims: Option<ThreeAnims>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ThreeAnims {
    pub front: [Option<String>; 3],
    /// `_overrideDownAnimation`'s `_down` bundle.
    #[serde(default)]
    pub down: Option<[Option<String>; 3]>,
}

impl ThreeRec {
    /// The clip the attack event is in (`part` as `Three::event`) for the
    /// bundle `down` (None: not known).
    pub fn event_anim(&self, down: Option<bool>, part: u8) -> Option<&str> {
        let a = self.anims.as_ref()?;
        let set = if down? { a.down.as_ref()? } else { &a.front };
        set.get(part as usize)?.as_deref()
    }

    /// The `_down` bundle plays other clips than the front one.
    pub fn down_anims_differ(&self) -> bool {
        self.anims.as_ref().is_some_and(|a| a.down.as_ref().is_some_and(|d| *d != a.front))
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct ThreeSet {
    pub begin: Option<f64>,
    pub begin_event: Option<f64>,
    pub one: Option<f64>,
    pub one_event: Option<f64>,
    pub end: Option<f64>,
    pub end_event: Option<f64>,
}

/// Compiled ThreePartOneshotAnimation playback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Three {
    pub begin: Option<Fp>,
    pub one: Fp,
    pub end: Fp,
    /// The attack event: (part 0 begin / 1 oneshot / 2 end, time in it).
    pub event: Option<(u8, Fp)>,
    pub min_scale: Fp,
    pub max_scale: Fp,
    pub begin_first_only: bool,
    /// The `_down` bundle is played (None: its direction source is not
    /// known; only asked for when its clips differ from the front ones).
    pub down: Option<bool>,
    /// C18 MultiMeleeAttack: the events of spells 2..n (`n_spells`) as
    /// (part, time in it); MultiMeleeAttack.OnWaitForTriggerDelta d__38
    ///  waits for the clip's next attack event.
    pub spells: [(u8, Fp); MAX_SPELLS],
    pub n_spells: u8,
}

impl Three {
    /// InitAnimation: the begin part (played when it exists and
    /// (!onlyFirst || firstAttack)) and the cooldown / clip-length ratio,
    /// clamped to `_minAnimScale` / `_maxAnimScale`.
    fn begin_and_ratio(&self, period: Fp, first: bool) -> (Fp, Fp) {
        let b = self.begin.filter(|_| first || !self.begin_first_only).unwrap_or(Fp::ZERO);
        let total = b + self.one + self.end;
        let mut ratio = period.div(total);
        if self.min_scale >= Fp::ZERO && ratio <= self.min_scale {
            ratio = self.min_scale;
        }
        if self.max_scale >= Fp::ZERO && self.max_scale <= ratio {
            ratio = self.max_scale;
        }
        (b, ratio)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct BackRec {
    pub clip: f64,
    pub event: Option<f64>,
}

/// The six original AbstractAnimatedAbility fields. DealWithFaceDirection
/// reads target/default/front/first/force; check_first_down is consumed by
/// animation selection, so it is retained separately from that decision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct FacingOptions {
    pub target: bool,
    pub default: bool,
    pub front: bool,
    pub first_target: bool,
    pub check_first_down: bool,
    pub force: bool,
}
#[derive(Deserialize)]
struct RawFile {
    units: BTreeMap<String, BTreeMap<String, Rec>>,
    /// / L25-29: exact field references, not path spelling.
    #[serde(default)]
    reference_lookup: BTreeMap<String, Option<[String;2]>>,
    #[serde(default)]
    facing: BTreeMap<String, FacingOptions>,
    #[serde(default)]
    facing_slots: BTreeMap<String, Vec<[Option<String>;2]>>,
    #[serde(default)]
    unit_fixed_rotation: BTreeMap<String,bool>,
}


fn file() -> &'static RawFile {
    static D: OnceLock<RawFile> = OnceLock::new();
    D.get_or_init(|| {
        let mut file=serde_json::from_str::<RawFile>(crate::rule_data_str!("attack_timing.json")).expect("attack_timing.json");
        for (path,reference) in &file.reference_lookup {
            let Some([unit,key])=reference else{continue;};
            let Some(rec)=file.units.get_mut(unit).and_then(|m|m.get_mut(key))else{continue;};
            if !rec.refused.as_ref().is_some_and(|s|s.contains("UberAnimationEffectEmitter")){continue;}
            if let Some(result)=crate::enemy_passive_event_hosts::emitter_timing(unit,path) {
                match result {Ok((clip,event))=>{rec.clip=Some(clip);rec.event=Some(event);rec.refused=None;},Err(why)=>rec.refused=Some(why)}
            }
        }
        file
    })
}
fn data() -> &'static BTreeMap<String, BTreeMap<String, Rec>> { &file().units }

pub fn facing_for_reference(reference:&str)->Option<FacingOptions> { file().facing.get(reference).copied() }
pub fn fixed_rotation_for(unit:&str)->Option<bool> {
    if let Some(v)=file().unit_fixed_rotation.get(unit) {return Some(*v);}
    // Token/Trap roots are extracted in their own prefab catalogue. The
    // Character field is shared; do not query the operator-only export for them.
    let raw=crate::predefined_assets::entity(unit)?;
    let root=raw["components"].as_array()?.iter().find(|c|c["kind"]=="unit")?;
    root["fields"]["_isFixedRotation"].as_i64().map(|v|v!=0)
}
/// Resolve the actual authored mode array and attack/combat reference tuple.
/// The fallback is the native GetCurrentAttackOrCombatAbility rule when an
/// owner has no dedicated combat ability, never a guessed path or policy.
pub fn facing_for_slot(unit:&str,mode:usize,combat:bool)->Result<FacingOptions,String> {let unit=crate::prefab::base_key(unit);
    let modes=file().facing_slots.get(unit).ok_or_else(||format!("{unit}: no native mode reference data"))?;
    let slots=modes.get(mode).ok_or_else(||format!("{unit}: native mode index {mode} outside {}",modes.len()))?;
    let reference=if combat {slots[1].as_ref().or(slots[0].as_ref())} else {slots[0].as_ref()}
        .ok_or_else(||format!("{unit}: native mode {mode} has no requested attack slot"))?;
    //  L49-73 / L72-143 cast the child. Neither group
    // is an AbstractAnimatedAbility; facing belongs to that child receiver.
    if reference.ends_with("#AbilityRandomGroup") || reference.ends_with("#AbilitySelectableGroup") {
        return Ok(FacingOptions::default());
    }
    facing_for_reference(reference).ok_or_else(||format!("{reference}: no AbstractAnimatedAbility facing source"))
}

///  L49-73: an already selected child is the facing receiver.
/// This only binds source data; selection/RNG/child cooldowns remain the
/// owning caller's operations and are never re-run by a facing request.
pub fn facing_for_group_child(unit:&str,mode:usize,combat:bool,child:usize)->Result<FacingOptions,String> {
    let rec=record_for_slot(unit,mode,combat)?.ok_or_else(||format!("{unit}: null group slot"))?;
    let group=rec.group.as_ref().ok_or_else(||format!("{unit}: selected child requested on a non-group slot"))?;
    let reference=group.references.get(child).and_then(|r|r.as_deref())
        .ok_or_else(||format!("{unit}: selected child {child} reference unknown"))?;
    facing_for_reference(reference).ok_or_else(||format!("{reference}: child facing source unknown"))
}

/// The compiled timing of one attack slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// None: no clip (m_attackTime = the cooldown, scale 1).
    pub clip: Option<Fp>,
    /// The hit point inside the clip (unscaled seconds): the first OnAttack
    /// event (`_waitForAttackEvent`), or `_preDelay`; None: the cast end.
    pub hit: Option<Fp>,
    pub wait_event: bool,
    pub max_anim_scale: Fp,
    pub escape: Fp,
    /// `_selectTargetTiming` 1: the targets are searched again at the spell.
    pub reselect: bool,
    /// ThreePartOneshotAnimation playback (`clip` is then None).
    pub three: Option<Three>,
    /// NoPreOneshotAnimation playback (`clip` is then None).
    pub nopre: Option<NoPre>,
    /// C18 MultiMeleeAttack: the unscaled hit points of spells 2..n
    /// (`n_spells` of them).
    pub spells: [Fp; MAX_SPELLS],
    pub n_spells: u8,
}

/// Found zero-length animation: the native denominator is binary32, not
/// FP division.:117-151 computes cooldown/0, applies the cap,
/// then FP(0*scale). With no cap, NaN -> raw 0 via FCVTZS #32
/// (FP(float), ARM ); a finite cap also gives raw 0.
/// Keep the float operations here so lookup failure never takes this path.
fn zero_clip_times(period: Fp, max_scale: Fp, hit: Option<Fp>) -> (Fp, Fp) {
    let mut scale = period.as_f32() / 0.0_f32;
    if scale <= 0.1_f32 { scale = 0.1_f32; }
    let cap = max_scale.as_f32();
    if cap >= 0.0 && cap <= scale { scale = cap; }
    let duration = Fp::from_f32(0.0_f32 * scale);
    let pre = hit.map(|h| Fp::from_f32(h.as_f32() * scale).min(duration)).unwrap_or(duration);
    (duration, pre)
}

pub(crate) fn zero_clip_attack_time(period: Fp, max_scale: Fp) -> Fp {
    zero_clip_times(period, max_scale, None).0
}

impl Timing {
    /// Some(0) is successful GetAnimationTime, unlike None (lookup failure).
    pub fn has_zero_clip(&self) -> bool { self.clip == Some(Fp::ZERO) }

    /// AbstractAnimatedAbility.UpdatePlaybackSpeed ordinary clip
    /// m_animScale. Specialized and zero-length clip hosts are separate.
    pub(crate) fn simple_anim_scale(&self, period: Fp) -> Option<Fp> {
        if self.three.is_some() || self.nopre.is_some() { return None; }
        let Some(clip) = self.clip else { return Some(Fp::ONE); };
        if clip <= Fp::ZERO { return None; }
        let mut scale = period.div(clip).max(Fp::from_ratio(1, 10));
        if self.max_anim_scale >= Fp::ZERO { scale = scale.min(self.max_anim_scale); }
        Some(scale)
    }

    /// (cast duration m_attackTime, pre-delay) for the attack time `period`,
    /// not the first attack of a state entry.
    pub fn times(&self, period: Fp) -> (Fp, Fp) {
        self.times_first(period, false)
    }

    /// As `times`; `first`: the cast of AttackState / CombatState.OnEnter
    /// (`_StartAttack(true)`).
    pub fn times_first(&self, period: Fp, first: bool) -> (Fp, Fp) {
        if let Some(t) = &self.three {
            let (b, ratio) = t.begin_and_ratio(period, first);
            let at = match t.event {
                Some((0, e)) if b > Fp::ZERO => Some(e),
                Some((0, _)) => None,
                Some((1, e)) => Some(b + e),
                Some((_, e)) => Some(b + t.one + e),
                None => None,
            };
            let pre = at.map(|a| a.mul(ratio).min(period)).unwrap_or(period);
            return (period, pre);
        }
        if let Some(n) = &self.nopre {
            // UpdatePlaybackSpeed: firstAttack ? `_animWithPre`: `_animNoPre`.
            let Some((t, ev)) = (if first { n.with_pre } else { n.no_pre }) else { return (period, period) };
            let mut ratio = period.div(t);
            if n.max_scale >= Fp::ZERO && n.max_scale <= ratio {
                ratio = n.max_scale;
            }
            let pre = ev.map(|e| e.mul(ratio).min(period)).unwrap_or(period);
            return (period, pre);
        }
        let Some(clip) = self.clip else {
            let pre = self.hit.map(|h| h.min(period)).unwrap_or(period);
            return (period, pre);
        };
        if clip == Fp::ZERO {
            return zero_clip_times(period, self.max_anim_scale, self.hit);
        }
        let scale = self.simple_anim_scale(period).expect("ordinary nonzero clip");
        let dur = clip.mul(scale);
        let pre = match self.hit {
            Some(h) => h.mul(scale).min(dur),
            None => dur,
        };
        (dur, pre)
    }

    /// ThreePartOneshotAnimation (PC rule-spec): the count-down from the cast
    /// to the attack event when the event is not in the first clip played.
    /// `<DoPlayAnimation>d__21.MoveNext` 1013e90 yields
    /// `AsyncUtil.WaitForFixedSeconds(float)` (d__0 68ff50: frameCnt =
    /// max(1, Mathf.RoundToInt(seconds / deltaPlayTime)), ties to even) on
    /// each earlier part's PlayAnimation length (clip / m_animSpeed, binary32
    /// from InitAnimation 1012c30), then plays the event's clip, whose event
    /// lands one frame earlier than an ordinary cast-start clip
    /// (`scheduler::cast_pre_delay_wait` - 1: that clip is stepped on the
    /// frame the begin wait ends). deltaPlayTime is FP.AsFloat(delta)
    /// (66fb30) = 0.0333333. PC c6-texas (20261117-185958): first attack
    /// cast 501, begin 0.35 s / dt = 10.50001 -> 11 frames, oneshot event
    /// 0.4667 x 0.7 = 9.8 -> 10 - 1 frames: hit 521 (ceil of the summed 20.3
    /// frames gave 522); melan cast 501 -> 15 + 15 - 1: hit 530.
    /// None: the event is in the first clip played (or no event wait) --
    /// `cast_pre_delay_wait` of `times_first`'s pre-delay is exact.
    pub fn three_pre_wait(&self, period: Fp, first: bool, dt: Fp) -> Option<Fp> {
        let t = self.three.as_ref().filter(|_| self.wait_event)?;
        let b = t.begin.filter(|_| first || !t.begin_first_only).filter(|b| *b > Fp::ZERO)?;
        let (part, e) = t.event?;
        if part == 0 { return None; }
        // InitAnimation: AsFloat(cooldown) / (end + begin + oneshot), clamped,
        // m_animSpeed = 1 / that (binary32).
        let mut scale = period.as_f32() / (t.end.as_f32() + b.as_f32() + t.one.as_f32());
        if t.min_scale >= Fp::ZERO && scale <= t.min_scale.as_f32() { scale = t.min_scale.as_f32(); }
        if t.max_scale >= Fp::ZERO && t.max_scale.as_f32() <= scale { scale = t.max_scale.as_f32(); }
        let speed = 1.0_f32 / scale;
        let fixed = |clip: Fp| -> i64 { ((clip.as_f32() / speed / dt.as_f32()).round_ties_even() as i64).max(1) };
        let mut frames = fixed(b);
        if part == 2 {
            // The oneshot clip is skipped when it has no length (empty name).
            if t.one > Fp::ZERO { frames += fixed(t.one); }
        }
        let ratio = { let mut r = period.div(b + t.one + t.end);
            if t.min_scale >= Fp::ZERO && r <= t.min_scale { r = t.min_scale; }
            if t.max_scale >= Fp::ZERO && t.max_scale <= r { r = t.max_scale; }
            r };
        // An event past the cast end: WaitForNextEvent's m_cachedDuration
        // timeout (`times_first` caps the pre-delay at the period).
        let before = if part == 2 { b + t.one } else { b };
        if (before + e).mul(ratio) > period { return None; }
        let pre = e.mul(ratio);
        // The clip started when the begin wait ends is already stepped on
        // that frame: one frame less than an ordinary cast-start clip.
        let event = if pre > Fp::ZERO { crate::systems::scheduler::cast_pre_delay_wait(pre, dt, true) - dt } else { Fp::ZERO };
        Some(dt.mul(Fp::from_int(frames)) + event)
    }

    /// The cast's count-down to its strike: `three_pre_wait`, else
    /// `scheduler::cast_pre_delay_wait` of the pre-delay `pre`.
    pub fn pre_wait(&self, period: Fp, first: bool, pre: Fp, dt: Fp) -> Fp {
        self.three_pre_wait(period, first, dt)
            .unwrap_or_else(|| crate::systems::scheduler::cast_pre_delay_wait(pre, dt, self.wait_event))
    }

    /// C18: the later spells' hit points (seconds after the cast start,
    /// scaled as `times`; capped at the cast end) for the attack time
    /// `period`. Empty for a single-spell slot.
    pub fn spell_times_first(&self, period: Fp, first: bool) -> Vec<Fp> {
        if let Some(t) = self.three.as_ref().filter(|t| t.n_spells > 0) {
            // ThreePart playback: the k-th spell on the k-th attack event of
            // the parts in play order (B1 s2 Chen: 0.6 + 1.5 s at 1.3 s,
            // events 0.4333 / 1.0 in the oneshot -> hits 19 / 29 frames).
            let (b, ratio) = t.begin_and_ratio(period, first);
            return t.spells[..t.n_spells as usize].iter().map(|&(p, e)| {
                let at = match p { 0 => e, 1 => b + e, _ => b + t.one + e };
                at.mul(ratio).min(period)
            }).collect();
        }
        self.spell_times(period)
    }

    /// As `spell_times_first` for a clip-played slot.
    pub fn spell_times(&self, period: Fp) -> Vec<Fp> {
        if self.n_spells == 0 {
            return Vec::new();
        }
        let Some(clip) = self.clip else { return Vec::new() };
        if clip == Fp::ZERO {
            return self.spells[..self.n_spells as usize].iter().map(|h| zero_clip_times(period, self.max_anim_scale, Some(*h)).1).collect();
        }
        let scale = self.simple_anim_scale(period).expect("ordinary nonzero clip");
        let dur = clip.mul(scale);
        self.spells[..self.n_spells as usize].iter().map(|s| s.mul(scale).min(dur)).collect()
    }
}

/// C18: the enemy reading -- as `compile` (front skeleton), a
/// MultiMeleeAttack slot with later spells refuses (C8 strikes the
/// additional hits in the first one's frame).
pub fn compile_enemy(r: Option<&Rec>) -> Result<Timing, String> {
    let t = compile(r, false)?;
    if t.n_spells > 0 {
        return Err(format!("MultiMeleeAttack {} spells on an enemy (the later spells are not modelled)", t.n_spells + 1));
    }
    Ok(t)
}

/// The record of `<unit>`'s `<mode>/<slot>` (slot "Attack" / "Combat").
pub fn lookup(unit: &str, mode: &str, slot: &str) -> Option<&'static Rec> {
    data().get(unit)?.get(&format!("{mode}/{slot}"))
}

/// / L25-29: resolve the actual mode array entry's field.
/// Known null remains null; missing bindings are errors, never a Default name
/// or Combat-to-Attack fallback. Replacement receivers are resolved separately.
pub fn record_for_slot(unit:&str, mode:usize, combat:bool)->Result<Option<&'static Rec>,String> {
    let modes=file().facing_slots.get(unit).ok_or_else(||format!("{unit}: native mode references absent"))?;
    let slots=modes.get(mode).ok_or_else(||format!("{unit}: mode index {mode} outside authored array"))?;
    let Some(reference)=slots[usize::from(combat)].as_deref() else {return Ok(None)};
    lookup_path(reference).map(Some).ok_or_else(||format!("{reference}: native slot timing reference absent or ambiguous"))
}

/// The record named by a bindings component path
/// `<unit>/[Modes/ or Mode/]<mode>/Body/<slot>` (enemy_attack_cast.json `path`).
pub fn lookup_path(path: &str) -> Option<&'static Rec> {
    // / L25-29: source reference lookup also covers custom
    // names, cross-mode references and the exact requested Combat object.
    // Missing or ambiguous references remain None, with no path-name alias.
    let [unit, key] = file().reference_lookup.get(path)?.as_ref()?;
    file().units.get(unit)?.get(key)
}

/// Compile a record (`back`: the unit faces UP): Err(reason) when the hit
/// point is not determined. A ThreePart `_down` bundle that differs from
/// the normal one refuses here (the facing is not known; `compile_dir`).
pub fn compile(r: Option<&Rec>, back: bool) -> Result<Timing, String> {
    compile_dir(r, back, None)
}

/// As `compile`; `down`: Some(the owner's logical faceDirection is DOWN).
/// This legacy API supplies no independent Entity.direction source.
pub fn compile_dir(r: Option<&Rec>, back: bool, down: Option<bool>) -> Result<Timing, String> {
    compile_directions(r, back, down, None)
}

///  L40-54: _faceToTarget chooses Entity.faceDirection;
/// otherwise it reads Entity.direction. Both are logical fields.
/// Legacy callers supplying only faceDirection cannot stand in for direction.
pub fn compile_directions(r: Option<&Rec>, back: bool, face_down: Option<bool>, body_down: Option<bool>) -> Result<Timing, String> {
    let Some(r) = r else { return Err("no attack slot record".into()) };
    if let Some(why) = &r.refused {
        return Err(why.clone());
    }
    let (clip, event) = match (&r.back, back) {
        (Some(b), true) => (Some(b.clip), b.event),
        _ => (r.clip, r.event),
    };
    if clip.is_some_and(|c| !c.is_finite() || c < 0.0) {
        return Err("invalid attack clip length".into());
    }
    let sp = match (&r.back_spells, back) {
        (Some(b), true) => b.as_slice(),
        _ => r.spells.as_slice(),
    };
    if sp.len() > MAX_SPELLS {
        return Err(format!("{} later spells (more than {MAX_SPELLS})", sp.len()));
    }
    if !sp.is_empty() && (clip.is_none() || r.three.is_some() || r.nopre.is_some()) {
        return Err("MultiMeleeAttack later spells without the ability clip".into());
    }
    let mut spells = [Fp::ZERO; MAX_SPELLS];
    for (i, s) in sp.iter().enumerate() {
        spells[i] = Fp::from_data(*s);
    }
    let hit = if r.wait_event { if clip.is_some() { event.map(Fp::from_data) } else { None } } else { Some(Fp::from_data(r.pre_delay)) };
    let mut use_down = false;
    let mut down_anim = Some(false);
    if let Some(t) = &r.three {
        let source = if t.down_face_to_target { face_down } else { body_down };
        if t.down.is_some_and(|d| d != t.front) {
            use_down = source
                .ok_or_else(|| "ThreePartOneshotAnimation _overrideDownAnimation: required faceDirection/direction source not known".to_string())?;
            down_anim = Some(use_down);
        } else if t.down.is_some() && t.down_anims_differ() {
            // Same timing, other clips: only the muzzle pose needs it.
            down_anim = source;
        }
    }
    let three = r.three.as_ref().map(|t| {
        let (s, sp3) = match (&t.back, back, t.down.filter(|_| use_down)) {
            (_, _, Some(d)) => (d, t.down_spells.as_deref().unwrap_or(&[])),
            (Some(b), true, None) => (*b, t.back_spells.as_deref().unwrap_or(&t.spells)),
            _ => (t.front, t.spells.as_slice()),
        };
        let mut spells = [(0u8, Fp::ZERO); MAX_SPELLS];
        for (i, &(p, e)) in sp3.iter().take(MAX_SPELLS).enumerate() {
            spells[i] = (p, Fp::from_data(e));
        }
        let n3 = sp3.len().min(MAX_SPELLS) as u8;
        let event = match (s.begin_event, s.one_event, s.end_event) {
            (Some(e), _, _) => Some((0u8, Fp::from_data(e))),
            (_, Some(e), _) => Some((1, Fp::from_data(e))),
            (_, _, Some(e)) => Some((2, Fp::from_data(e))),
            _ => None,
        };
        let z = |v: Option<f64>| v.map(Fp::from_data).unwrap_or(Fp::ZERO);
        Three {
            begin: s.begin.map(Fp::from_data),
            one: z(s.one),
            end: z(s.end),
            event,
            min_scale: Fp::from_data(t.min_scale),
            max_scale: Fp::from_data(t.max_scale),
            begin_first_only: t.begin_first_only,
            down: down_anim,
            spells,
            n_spells: n3,
        }
    });
    let nopre = r.nopre.as_ref().map(|n| {
        let s = match (&n.back, back) {
            (Some(b), true) => *b,
            _ => n.front,
        };
        let part = |c: Option<f64>, e: Option<f64>| c.filter(|c| *c > 0.0).map(|c| (Fp::from_data(c), e.map(Fp::from_data)));
        NoPre { with_pre: part(s.with_pre, s.with_pre_event), no_pre: part(s.no_pre, s.no_pre_event), max_scale: Fp::from_data(n.max_scale) }
    });
    Ok(Timing {
        nopre,
        clip: clip.map(Fp::from_data),
        hit,
        wait_event: r.wait_event,
        max_anim_scale: Fp::from_data(r.max_anim_scale),
        escape: Fp::from_data(r.escape_time),
        reselect: r.select_timing == 1,
        spells,
        n_spells: three.as_ref().map_or(sp.len() as u8, |t| if t.n_spells > 0 { t.n_spells } else { sp.len() as u8 }),
        three,
    })
}

/// P3 (11-19): the waits of a MultiMeleeAttack's later spells.
/// `_waitAttackEventForAllAttacks`: OnWaitForTriggerDelta d__38 MoveNext
///  (PC rule-spec) waits (WaitWhileForFixedSeconds, timeout
/// m_cachedDuration) until the MultiEventListener receives the clip's next
/// attack event, then ConsumeNext -- the spell is due on the frame the clip
/// reaches that event, not after the seconds between the events. The clip
/// clock is the frame count x the float32 frame delta (假设: Unity's
/// animator time; 1/30 as f32 = 0.033333335 > 1/30, while the fixed-point
/// delta is just below it). B1 s4 bpipe S3 (events 0.4667 / 0.5667 /
/// 0.6667 s): device spells 3 / 3 frames apart (1049 / 1052 / 1055); the
/// summed seconds took 4 / 3. Each wait is whole frames x `dt`, so the
/// cast's countdown reaches zero exactly on the frame.
pub(crate) fn spell_event_waits(first: Fp, spells: &[Fp], dt: Fp) -> Vec<Fp> {
    let step = dt.as_f32();
    let frame_of = |t: Fp| {
        let t = t.as_f32();
        let mut n = (t / step).floor().max(0.0) as i64;
        while (n as f32) * step < t {
            n += 1;
        }
        n
    };
    let mut prev = frame_of(first);
    spells
        .iter()
        .map(|t| {
            let n = frame_of(*t).max(prev);
            let wait = dt.mul(Fp::from_int(n - prev));
            prev = n;
            wait
        })
        .collect()
}

#[cfg(all(test, feature = "repo-tests"))]
mod p3_spell_event_waits {
    use crate::fp::Fp;
    /// B1 s4 PC rule-spec: bpipe S3 events 0.4667 / 0.5667 / 0.6667 s at scale 1
    /// -> later spells 3 and 3 frames after the first (1049 / 1052 / 1055).
    #[test]
    fn bpipe_s3_spells_land_three_frames_apart() {
        let dt = Fp::from_data(1.0 / 30.0);
        let f = |x: f32| Fp::from_data(x as f64);
        let w = super::spell_event_waits(f(0.466_666_67), &[f(0.566_666_66), f(0.666_666_7)], dt);
        assert_eq!(w, vec![dt.mul(Fp::from_int(3)), dt.mul(Fp::from_int(3))]);
    }
}
