//! Battle.Abilities.ThreePartOneshotAnimation (an
//! `AbilityStandard.Behaviour`; rule-spec-pc spec, RVA after the name).
//!
//! The whole class, read for battle state:
//! * `Init` 1012ee0 (token ): base Behaviour.Init, then
//!   m_default (+0x80) = (`_beginAnim`, `_oneshotAnim`, `_endAnim`).
//! * `OnCastStart` 1013050: base Behaviour.OnCastStart; with
//!   `_faceToTarget` (+0x58) the owner turns to the input target
//!   (`Entity.FaceToTarget`, L72-97) -- owner facing IS battle state; then
//!   `_GetAnimBundle` and StartBattleCoroutine(DoPlayAnimation(bundle)) into
//!   m_coroutine (+0x70).
//! * `<DoPlayAnimation>d__21.MoveNext` 1013e90: when m_hasBeginAnim, plays
//!   begin through the owner animator (virtual hook, non-loop) and
//!   WaitForFixedSeconds(its returned length); when the oneshot name is not
//!   null/empty, the same; when m_hasEndAnim, the end clip; then returns
//!   false. It never emits an ability event, never finishes, interrupts or
//!   blocks the ability, and touches no Buff / attribute / mode.
//! * `UpdatePlaybackSpeed` 10133d0: playbackSpeed =
//!   InitAnimation; with `_fixAnimWhenCooldownSlow` (+0x38) a slower new
//!   m_animSpeed while casting re-speeds the owner animator (virtual hook).
//!   `AbilityStandard.DoUpdatePlaybackSpeed` 5fd1b0 stores the value only in
//!   m_playbackSpeed, whose readers are effect/projectile presentation
//!   (CreateEffect 10e3a00, CreateLineEffect 10e43d0, Effect.*...).
//! * `InitAnimation` 1012c30: ratio = ability.get_cooldown /
//!   (t_begin + t_oneshot + t_end) (owner GetAnimationTime of each part; a
//!   missing clip counts 0, and begin counts only when it will be played),
//!   raised to `_minAnimScale` / lowered to `_maxAnimScale` when that is >= 0;
//!   m_animSpeed = 1 / ratio. Animator speed only.
//! * `_GetAnimBundle` 1013660: `_overrideDownAnimation` picks `_down` when the
//!   owner's faceDirection (`_faceToTarget`) / direction is DOWN -- a read.
//! * `OnEvent` 1013340 (ev 1 = ON_DETACHED) and `OnCastFinish` 1012fd0 call
//!   `_ClearCoroutine` 1013570 (StopBattleCoroutine of m_coroutine) only.
//!
//! Cast timing stays the owning AbstractAnimatedAbility's:
//! `AbstractAnimatedAbility.UpdatePlaybackSpeed` f91530 derives m_attackTime
//! and m_preDelay from the ability's own `_animKey` alone (behaviours are
//! not read; an empty key fails GetAnimationTime: m_attackTime = cooldown,
//! m_preDelay = min(cooldown, `_preDelay`)). The chain's clip events can
//! reach the ability only through `EasyToStartAbility._OnReceiveEvent`
//! f9c4f0 (m_receivedEvent), which only the `_waitForAttackEvent` pre-delay
//! wait reads.
//!
//! Hence, beside an owner that does not wait for the attack event and with
//! `_faceToTarget` off, the behaviour is presentation: it owns no Behaviour
//! event slot with battle effect and adds nothing to the compiled plan.
//! Every serialized field is listed; anything else refuses.
use crate::prefab::Comp;

/// rule-spec fields.jsonl `Battle.Abilities.ThreePartOneshotAnimation`
/// (tokens..); m_* are runtime state.
pub(crate) const FIELDS: &[&str] = &[
    "_beginAnim", "_oneshotAnim", "_endAnim", "_fixAnimWhenCooldownSlow", "_overrideDownAnimation",
    "_down", "_faceToTarget", "_minAnimScale", "_maxAnimScale", "_onlyPlayBeginAnimWhenFirstAttack",
];
/// `ThreePartOneshotAnimation.AnimationBundle` (..).
const BUNDLE: &[&str] = &["beginAnim", "oneshotAnim", "endAnim"];

/// Admit one serialized ThreePartOneshotAnimation on an owning ability whose
/// `_waitForAttackEvent` is `owner_waits_for_attack_event`. Ok means the
/// behaviour changes no battle state (see the module doc); the branches that
/// do (owner facing, chain-event pre-delay) refuse explicitly.
pub(crate) fn admit(c: &Comp, owner_waits_for_attack_event: bool) -> Result<(), String> {
    if c.class != "ThreePartOneshotAnimation" { return Err(format!("{} is not ThreePartOneshotAnimation", c.class)); }
    if let Some(k) = c.opts.keys().find(|k| !FIELDS.contains(&k.as_str())) {
        return Err(format!("ThreePartOneshotAnimation field {k} unknown"));
    }
    if !c.buffs.is_empty() || !c.nodes.is_empty() { return Err("ThreePartOneshotAnimation payload unknown".into()); }
    for k in ["_beginAnim", "_oneshotAnim", "_endAnim"] {
        if c.opts.get(k).is_some_and(|v| !v.is_string()) { return Err(format!("ThreePartOneshotAnimation {k} invalid")); }
    }
    for k in ["_minAnimScale", "_maxAnimScale"] {
        if c.opts.get(k).is_some_and(|v| !v.as_f64().is_some_and(f64::is_finite)) { return Err(format!("ThreePartOneshotAnimation {k} invalid")); }
    }
    let flag = |k: &str| -> Result<bool, String> {
        match c.opts.get(k) {
            None => Ok(false),
            Some(v) => v.as_bool().or(match v.as_i64() { Some(0) => Some(false), Some(1) => Some(true), _ => None })
                .ok_or_else(|| format!("ThreePartOneshotAnimation {k} invalid")),
        }
    };
    for k in ["_fixAnimWhenCooldownSlow", "_overrideDownAnimation", "_onlyPlayBeginAnimWhenFirstAttack"] { flag(k)?; }
    if let Some(down) = c.opts.get("_down") {
        let ok = down.as_object().is_some_and(|m| m.iter().all(|(k, v)| BUNDLE.contains(&k.as_str()) && v.is_string()));
        if !ok { return Err("ThreePartOneshotAnimation _down invalid".into()); }
    }
    // OnCastStart 1013050 L72-97: Entity.FaceToTarget(input target) changes
    // the owner's facing, which directional ranges and auras read.
    if flag("_faceToTarget")? {
        return Err("ThreePartOneshotAnimation _faceToTarget (OnCastStart Entity.FaceToTarget) unsupported".into());
    }
    // With the owner waiting for the attack event, the pre-delay ends at the
    // chain's OnAttack (begin/oneshot/end scaled by InitAnimation), not at
    // the owner's own clip; that timing is not hosted by this caller.
    if owner_waits_for_attack_event {
        return Err("ThreePartOneshotAnimation chain attack event (_waitForAttackEvent) unsupported".into());
    }
    Ok(())
}
