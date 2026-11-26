//! C12-O operator skill prefabs through the component interpreter.
//!
//! A skill whose prefab's logic classes are one `CastSkill` and one
//! `ActiveBuffAbility` (`data/operator_prefabs.json` `skills`, from
//! `bindings/skills.json`) runs as the prefab says:
//!
//! * CastSkill (backend CastSkill, C2 SP / charges / trigger rules): the cast
//!   starts the skill for the level `duration`; its attack blackboard
//!   (`attack@` keys of the level blackboard, written into mode
//!   `_attackBlackboardModeIndex`; -1 every mode) scales the normal attack
//!   (`atk_scale` / `times` / `max_target`, the C2 AttackMod) or names the
//!   mode attack's `_activeBuffs` (`stun` / `sluggish`, C10-O hit crowd
//!   control); any other `attack@` key refuses.
//! * ActiveBuffAbility.DoOnSpellStart (rule-spec spec): every
//!   `_buffs` entry is added to the owner (source owner, the ability
//!   blackboard = the skill level blackboard) and kept in the ability's
//!   list; ActiveBuffAbility.StopAffect (rule-spec): Entity.RemoveBuffs(that
//!   list) when the skill stops affecting -- so an INFINITY skill buff lives
//!   exactly the skill duration, and its ON_BUFF_FINISH runs then.
//! * The buffs bind through `component::bind_buff` (attribute modifiers,
//!   templates through the C8 node interpreter): `empty` -> modifiers only;
//!   `switch_mode` / `switch_mode_restart_fsm` -> SwitchMode(bb `mode`) at
//!   ON_BUFF_START, SwitchMode(restoreDefault) at ON_BUFF_FINISH, executed
//!   by the shared `comp_switch_mode` (systems/components.rs, the enemy
//!   SwitchMode path). Only SwitchMode nodes on the owner are accepted.
//! * ActiveBuffAbility `_selector` SelfSelector: the owner (the buffs go to
//!   the owner either way).
//! * BuffAfterAffecting (C8 class: rule-spec OnEvent / OnTick
//!    / OnStopAffect ): once the ability stops
//!   affecting, every `_buffs` entry is added to the owner (source owner,
//!   the ability blackboard) -- at the skill end, owner alive.
//! * The switched-into mode (`Character._modes[mode]`): its normal attack
//!   (opprefab.rs ModeAttack) may differ from the Default one only where M1
//!   runs the difference (C10-O: damage type, all-blocked selector,
//!   `_activeBuffs` crowd control); its talent copies compile per mode
//!   (opcomp.rs); any other logic object under the mode refuses.
//! * The ability blackboard is the level blackboard plus `duration` = the
//!   level duration (see `compile_comps`), so a LIMITED skill buff lives the
//!   skill duration.
//! * Default mode: Character._GetDefaultModeIndex (rule-spec ): the
//!   talents' / skill's `_defaultModeIndex` when >= 0 and inside `_modes`,
//!   else 0; a CastSkill `_defaultModeIndex` > 0 refuses, so restoreDefault
//!   is mode 0.
//!
//! Every level blackboard key must be read by a compiled object; a key
//! nothing reads refuses the skill (the original might read it somewhere
//! M1 does not see). The description is asserted as for talents
//! (`opcomp::text_check`); a mismatch is listed, the prefab runs.

use crate::buff::AttackMod;
use crate::component::{CAbility, CBuff, CKind};
use crate::fp::Fp;
use crate::prefab::Comp;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// A compiled skill prefab.
#[derive(Clone, Debug, Default)]
pub struct SkillPlan {
    pub(crate) operator_attack_cast: Option<std::sync::Arc<crate::operator_attack_cast::Plan>>,
    pub(crate) mode_buff_targets: BTreeMap<u8, crate::replacement::TargetSpec>,
    pub(crate) mode_buff_projectile: Option<std::sync::Arc<crate::nodes::ProjSpec>>,
    /// AttachOrDetachSkill.DoCast attaches owner Buffs before OnSkillStart.
    pub(crate) attach_before_skill_start: bool,
    /// Probability supplied to the active mode talent by its skill blackboard.
    pub(crate) mode_attack_talent_chance: Option<Fp>,
    pub(crate) hit_buffs_last_spell: bool,
    pub(crate) native_burst: Option<std::sync::Arc<crate::burst_attack::Plan>>,
    /// SkillSubTalents.Awake children, assigned from the selected talent map.
    pub sub_talent_comps: Vec<Comp>,
    pub sub_talent_indices: Vec<usize>,
    pub predefined_summon: Option<std::sync::Arc<crate::predefined_summon::Plan>>,
    /// [STUB UnitMode] Exact literal-host mode(s), with a charged alternative.
    pub literal_general_modes: Option<(u8, Option<u8>)>,
    pub literal_general_token_mode: Option<u8>,
    pub relic_device_born:Option<crate::relic_remaining_devices::Born>,
    pub relic_toolgun:Option<crate::relic::Bb>,
    pub no_level: Option<std::sync::Arc<crate::skill_no_level::Plan>>,
    /// [STUB ReplacementSkill] Additional ground range damage on an ordinary attack.
    pub next_attack_range: Option<std::sync::Arc<crate::next_attack_range::Plan>>,
    /// [STUB ReplacementSkill] Compound next-attack clauses, O09 slice.
    pub next_attack_extra: Option<std::sync::Arc<crate::next_attack_extra::Plan>>,
    /// [STUB ReplacementSkill] Complete compound next-attack/support text.
    pub replacement_remaining: Option<std::sync::Arc<crate::replacement_remaining::Plan>>,
    pub other_modes_remaining: Option<std::sync::Arc<crate::skill_other_modes::Plan>>,
    pub other_dependencies: Option<std::sync::Arc<crate::skill_other_dependencies::Plan>>,
    pub other_remaining: Option<std::sync::Arc<crate::skill_other_remaining::Plan>>,
    pub other_lz: Option<std::sync::Arc<crate::prefab_other_lz::Plan>>,
    pub other_lz_tokens: Option<std::sync::Arc<crate::prefab_other_lz_tokens::Plan>>,
    pub other_lz_attacks: Option<std::sync::Arc<crate::prefab_other_lz_attacks::Plan>>,
    pub other_ak: Option<std::sync::Arc<crate::prefab_other_ak::Plan>>,
    /// [STUB RangedAttackWithExtraActions] Event-selected literal projectiles.
    pub ranged_extra: Option<std::sync::Arc<crate::prefab_ranged_extra::Plan>>,
    /// [STUB AppearSkill/BasicSkill] Literal deployment and event effects.
    pub passive: Option<std::sync::Arc<crate::passive::Plan>>,
    /// [STUB BasicSkill/ReplacementSkill] Literal instant-damage clauses.
    pub instant_damage: Option<std::sync::Arc<crate::instant_damage::Plan>>,
    /// [STUB BasicSkill/ReplacementSkill] Literal talent/probability/cost clauses.
    pub talent_probability_cost: Option<std::sync::Arc<crate::talent_probability_cost::Plan>>,
    /// [STUB MultiTargetAttackAbility] Complete literal area/burst clauses.
    pub multi_target: Option<std::sync::Arc<crate::multi_target::Plan>>,
    pub area_lifetime: Option<std::sync::Arc<crate::area_lifetime::Plan>>,
    pub area_defense: Option<std::sync::Arc<crate::area_defense::Plan>>,
    pub area_trap: Option<std::sync::Arc<crate::area_trap::Plan>>,
    pub area_support: Option<std::sync::Arc<crate::area_support::Plan>>,
    pub active_buff_text: Option<std::sync::Arc<crate::prefab_active_buff::Plan>>,
    pub tv_core: Option<crate::prefab_active_tv_core::Plan>,
    pub tv_attack: Option<crate::prefab_active_tv_attack::Plan>,
    pub tv_support: Option<crate::prefab_active_tv_support::Plan>,
    pub tv_tokens: Option<crate::prefab_active_tv_tokens::Plan>,

    pub area_mode: Option<std::sync::Arc<crate::area_mode::Plan>>,
    pub area_funnel: Option<std::sync::Arc<crate::area_funnel::Plan>>,
    /// [STUB ActiveBuffAbility/AuraAbility] Complete O01 text effects.
    pub crowd: Option<std::sync::Arc<crate::crowd_control::Plan>>,
    pub displacement: Option<std::sync::Arc<crate::crowd_displacement::Plan>>,
    pub summons: Option<std::sync::Arc<crate::crowd_summons::Plan>>,
    pub special_cc: Option<std::sync::Arc<crate::crowd_special::Plan>>,
    /// [STUB Heal] Literal text and selected blackboard, through ordinary casting.
    pub healing: Option<std::sync::Arc<crate::healing_skill::Plan>>,
    /// [STUB CastSkillWithLimitTimes] Ammo text through the ordinary skill host.
    pub ammo: Option<std::sync::Arc<crate::ammo::Plan>>,
    /// [STUB BasicSkill] Authored maximum uses; true keeps the count across deployments.
    pub trigger_limit: Option<(u32, bool)>,
    /// BasicSkill._extraAbilities readiness toggles, attached with the owner.
    pub ready_abilities: Vec<CAbility>,
    /// Source CastSkill + AnimatedActionToTargetAbility target-Buff cast.
    pub target_text: Option<std::sync::Arc<crate::prefab_target_cast::Plan>>,
    pub target_cast: Option<std::sync::Arc<crate::target_skill::Plan>>,
    pub ability_group: Option<std::sync::Arc<crate::prefab_ability_group::Plan>>,
    pub around_target: Option<std::sync::Arc<crate::prefab_around_target::Plan>>,
    pub group_cast: Option<std::sync::Arc<crate::group_skill::Plan>>,
    /// CastSkillWithCost.m_requiredCost, read from its skill blackboard.
    /// None on an ordinary CastSkill (predefined skill host).
    pub required_cost: Option<i64>,
    /// Explicit BasicSkill._allowSpRecoveryWhenAffecting asset field.
    /// None means the source asset is missing, never default false.
    pub recover_sp_when_affecting: Option<bool>,
    /// Optional explicit SP-recovery flag supplied by custom/original profile data.
    pub custom_recover_sp: Option<bool>,
    /// Member indices of ActiveAbilityWrapper in the owner's common
    /// CAbility table; attached only during this skill's affect lifetime.
    pub wrapped_indices: Vec<usize>,
    /// ActiveBuffAbility `_buffs`, bound to the level blackboard.
    pub buffs: Vec<CBuff>,
    /// The attack blackboard's atk scale / times / max targets (None: none).
    pub attack: Option<AttackMod>,
    /// `_modes` index the skill buffs switch into, and its mode name.
    pub mode: Option<(u8, String)>,
    /// `_restartFSM` of the switch.
    pub restart: bool,
    /// C10-O hit crowd control from the attack blackboard.
    pub hit_cc: crate::skill::HitCc,
    /// P3 (11-19): the skill mode attack's `_activeBuffs` that are Buff
    /// templates (saga S3 `saga_s_3[hit]`), bound to the attack blackboard
    /// (the level's `attack@` keys): added to each hit target while the
    /// skill mode runs (systems/opcc.rs).
    pub hit_buffs: Vec<CBuff>,
    /// BuffAfterAffecting `_buffs`, added to the owner when the skill ends.
    pub after: Vec<CBuff>,
    /// Level duration <= 0: the skill runs until the owner leaves.
    pub infinite: bool,
    pub text_diff: Vec<String>,
    /// C20: CastSkill `_switchToState` (the cast runs in SKILL 4).
    pub switch_state: bool,
    /// C20: ActiveBuffAbility `_waitForCasting` (EasyToStart pre / post
    /// delays instead of the one-frame yields).
    pub wait_casting: bool,
    /// C20: CastSkill `_playSkillBeginAnim` (a begin animation / chant
    /// before the ability cast).
    pub begin_anim: bool,
    /// C20: CastSkill `_beginAnim` / `_beginAnimDown` (animator keys).
    pub begin_key: String,
    pub begin_key_down: String,
    /// T09a: a predefined token's active skill (CastSkill +
    /// AnimatedActionToTargetAbility) -- the cast selects targets and adds
    /// the ability's `_activeBuffs` to them; `buffs` above are those buffs.
    pub cast: Option<TokenCast>,
    /// T11b: `BuffToOwnerDuringAbility` behaviours bound on the wrapper
    /// ability object (`OnEvent` reached from
    /// AbilityStandard.OnEvent L92-115 over the ability's
    /// `m_behaviours` array at +0x100): `_buffs` are added to the owner at
    /// `start` and removed at `end` (exact uids, `m_buffUid` +0x38).
    pub during: Vec<DuringAbility>,
    /// R2 BuffDuringSkill `_buffs` (OnSkillStart: added to the
    /// owner, source owner, the skill blackboard; OnSkillEnd ->
    /// _ClearBuffs removes exactly them), bound like the
    /// ActiveBuffAbility buffs and held in the same skill buff list.
    pub skill_start: Vec<CBuff>,
    /// R2 CastSkillWithSuspendable `_buffsWhenDiscard` (UseSkill:
    /// a cast while affecting discards the skill, adding these to the
    /// owner); None on a plain CastSkill. R4: a skill order for the
    /// affecting skill runs the discard (systems/skills.rs discard_skill).
    pub discard: Option<Vec<CBuff>>,
    /// R2 `talent@` level keys (BattleDataConverter.OverrideTalentBlackboardIfExist
    ///  writes them into the `_applyBlackboardBySkill` talent's
    /// blackboard; body not read): data.rs checks the talent that takes them.
    pub talent_keys: Vec<String>,
    /// P3 (11-19): level blackboard keys no compiled object reads, let
    /// through as display values from the evidence table DISPLAY_KEYS in
    /// compile_comps (假设; audit list in P3 b1/literal-census.md).
    pub display_keys: Vec<String>,
    /// T11b: `ActiveAbilityWrapper._preDelay` (`get_preDelay`,
    /// read by AbilityStandard._DoCast): EasyToStartAbility waits it before
    /// OnSpellStart, so the attach and the ON_SPELL_ON event happen that much
    /// after the cast start (ON_CAST_START 2 is on the trigger frame).
    pub wrapper_pre_delay: Fp,
}

/// T11b: one `BuffToOwnerDuringAbility` behaviour of a wrapped skill.
/// Fields: `_startEvent` +0x20, `_endEvent` +0x24, `_buffs` +0x28,
/// `_forceFinishBuffOnCastEnd` +0x30 (rule-symbols fields.jsonl).
#[derive(Clone, Debug)]
pub struct DuringAbility {
    /// `AbilityStandard.Event` that adds `buffs` (4 = ON_SPELL_ON).
    pub start: u8,
    /// `AbilityStandard.Event` that removes them (3 = ON_CAST_END).
    pub end: u8,
    /// `_forceFinishBuffOnCastEnd`: clear them on ON_CAST_END (3) too, when
    /// the start event already ran ( L60-64).
    pub clear_on_cast_end: bool,
    pub buffs: Vec<CBuff>,
}

/// Bind the wrapper behaviour without using buff success as its event state.
/// BuffToOwnerDuringAbility.OnEvent L40-60; the constructor
///  creates an empty BuffData array and UID list, so empty is valid.
pub(crate) fn bind_during_ability(c: &Comp, bb: &dyn Fn(&str) -> Option<f64>) -> Result<DuringAbility, String> {
    {}
    for k in c.opts.keys() {
        if !matches!(k.as_str(), "_startEvent" | "_endEvent" | "_forceFinishBuffOnCastEnd" | "_selector" | "_attachPassiveBuffsOnDummy") {
            return Err(format!("BuffToOwnerDuringAbility {k}"));
        }
    }
    if c.opts.get("_selector").is_some_and(|v| !v.is_null()) {
        return Err("BuffToOwnerDuringAbility _selector".into());
    }
    if c.buffs.keys().any(|k| k != "_buffs") { return Err("BuffToOwnerDuringAbility buff lists".into()); }
    let start = c.opt_i64("_startEvent");
    let end = c.opt_i64("_endEvent");
    if !(0..=8).contains(&start) || !(0..=8).contains(&end) {
        return Err(format!("BuffToOwnerDuringAbility events {start}/{end}"));
    }
    let restored = true;
    // Existing wrapper producers: _DoCast.MoveNext (2),
    // OnSpellStart L66-74 (4), OnCastEnd L41 ->
    // AbilityStandard.OnCastEnd (3). The current81 OnDetached
    //  is now readable; its subscription-removal and event1 producer
    // are not connected to this skill Host. Child detach is not wrapper
    // detach; other event configurations therefore still refuse.
    if (!matches!(start, 2 | 3 | 4) || !matches!(end, 2 | 3 | 4)) {
        return Err(format!("BuffToOwnerDuringAbility event producer missing {start}/{end}"));
    }
    let mut buffs = Vec::new();
    for b in c.buffs.get("_buffs").into_iter().flatten() {
        if let Some(cb) = crate::component::bind_buff(b, bb, true, true)
            .map_err(|e| format!("BuffToOwnerDuringAbility buff {e}"))? {
            buffs.push(cb);
        }
    }
    {}
    Ok(DuringAbility { start: start as u8, end: end as u8,
        clear_on_cast_end: c.opts.get("_forceFinishBuffOnCastEnd").and_then(Value::as_bool)
            .unwrap_or_else(|| c.opt_i64("_forceFinishBuffOnCastEnd") != 0), buffs })
}

/// T09a: the target-cast shape of a predefined token's active skill.
#[derive(Clone, Debug)]
pub struct TokenCast {
    pub min_targets:usize,
    /// `AdvancedSelector` of the ability, with `AutoLoadBoxRange` as the
    /// owner's current range (target-cast abilities).
    pub selector: Option<std::sync::Arc<crate::selector_runtime::SelectorSpec>>,
    /// A no-target straight projectile (RangedAttack `_selectTargetSource` 2
    /// without a selector, e.g. sktok_ballis).
    pub attack: Option<TokenAttack>,
    /// `AnimatedActionToTargetAbility._preDelay` / `RangedAttack._preDelay`
    /// (`AbilityStandard` StartCastingInternal -> `_DoCast` waits it before
    /// DoCastOnTargets).
    pub pre_delay: Fp,
    /// T10a: the `MeleeAttack` cast shape (sktok_emp): the ability's attack
    /// packet on every `AdvancedSelector` target after its `_activeBuffs`.
    pub melee: Option<TokenMelee>,
    /// T10a: `ActionToOwner` `_runActionOnEvent` 3 actions, run at the
    /// ability cast end (`ActionToOwner.OnEvent` -> `_RunActions`
    /// with source = target = owner).
    pub on_cast_end: Vec<crate::nodes::Op>,
}

/// T10a: the damage packet of a `MeleeAttack` cast (`AbstractBasicAttack`
/// creates/replaces the damage node; `MeleeAttack` inherits
/// `AbilityStandard.DoCastOnTargets` / `OnCastOnTarget`
/// , which adds the buffs first and runs the action nodes --
/// the damage node -- after them).
#[derive(Clone, Debug)]
pub struct TokenMelee {
    pub atk_scale: Fp,
    pub dtype: crate::data::DamageType,
}

/// BuffDuringSkill carries the ability's known level blackboard. Consumers
/// such as AssignBuffBlackboardFromOthers read a sibling marker's data, even
/// when that marker has no graph of its own.
pub(crate) fn retain_level_blackboard(buff: &mut CBuff, bb: &BTreeMap<String,f64>) {
    for (key,value) in bb {
        match buff.peek.iter_mut().find(|x|x.0.eq_ignore_ascii_case(key)) {
            Some((_,v)) if v.is_none()=>*v=Some(*value as f32),
            Some(_)=>{},
            None=>buff.peek.push((key.clone(),Some(*value as f32))),
        }
    }
}

/// T09a: the RangedAttack straight-projectile shape of a token skill.
#[derive(Clone, Debug)]
pub struct TokenAttack {
    pub projectile: String,
    pub speed: Fp,
    pub radius: Fp,
    pub atk_scale: Fp,
    pub dtype: crate::data::DamageType,
    pub side: i64,
    pub category: i64,
    pub motion: i64,
}

/// The skill prefab's logic components (`skcom_x[n]` falls back to `skcom_x`).
pub fn prefab(skill_id: &str) -> Option<&'static [Comp]> {
    let s = &crate::opcomp::data().skills;
    s.get(skill_id).or_else(|| skill_id.split_once('[').and_then(|(b, _)| s.get(b))).map(Vec::as_slice)
        .or_else(||crate::skill_root_inputs::channel_components(skill_id))
}

/// CastSkill fields with no M1 effect: presentation, voice, UI, the
/// born-phase cast flags (M1 deploys without a born phase), the attack /
/// range blackboard mode indices (checked below), `_switchToState` (FSM
/// state after the cast; attacks settle in their tick),
/// `_uninterruptibleOnAbilityPredelay` (no M1 interrupt source),
/// `_allowNoTarget` (the C2 auto trigger rule casts with a target
/// 假设：; C20 `4`: the ability's own
/// `ActiveBuffAbility.get_allowNoTarget` is always true, so the
/// auto trigger needs no target).
const CAST_OK: &[&str] = &[
    "_allowNoTarget", "_attackBlackboardModeIndex", "_rangeIdModeIndex", "_rangeIdUsageType", "_beginAnim", "_beginAnimDown", "_beginEffect", "_canCastDuringBorn", "_canSwitchDuringBorn", "_playCharWordVoice", "_playSkillBeginAnim", "_switchToState", "_uninterruptibleOnAbilityPredelay", "_hidden", "_showSpBarEvenHidden", "_hideRangeToShow",
];

/// ActiveBuffAbility fields with no M1 effect (dummy attach, cooldown reset
/// strategy of a skill ability, animation waits: M1 holds no cast
/// animation 假设：); `_checkBuffEarlyFinish` is checked below.
const ABILITY_OK: &[&str] = &["_attachPassiveBuffsOnDummy", "_resetCdStrategy", "_waitForAttackEvent", "_interruptAbilityOnDetach", "_waitForCasting", "_checkBuffEarlyFinish"];

/// [STUB BasicSkill] The level's skill_max_trigger_time and the prefab's
/// _maxTriggerTime / _limitGlobalTriggerTime implement literal use limits
/// such as Susuro's "同一次作战中最多使用2次". No character-ID dispatch.
pub(crate) fn cast_trigger_limit(cast: &Comp, level: &Value) -> Result<Option<(u32, bool)>, String> {
    let bb = crate::skill::blackboard(&level["blackboard"]);
    let max = bb.get("skill_max_trigger_time").copied()
        .unwrap_or_else(|| cast.opts.get("_maxTriggerTime").and_then(Value::as_f64).unwrap_or(-1.0));
    if max == -1.0 { return Ok(None); }
    if !max.is_finite() || max < 0.0 || max.fract() != 0.0 || max > u32::MAX as f64 {
        return Err("CastSkill invalid maximum trigger count".into());
    }
    Ok(Some((max as u32, cast.opt_i64("_limitGlobalTriggerTime") != 0)))
}

/// Review round 5: the operator CastSkill field rules of `compile_comps`
/// for a cast that switches into no mode (the wrapped-skill route,
/// trap_runtime.rs `compile_operator_wrapped_skill`): no buff lists, every
/// option in CAST_OK or the conditional reads below; a mode / attack /
/// range blackboard index > 0 refuses as in compile_comps without a switch
/// (an attack index with attack@ keys, a range index with a level rangeId).
pub(crate) fn operator_cast_check(cast: &Comp, level: &Value) -> Result<(), String> {
    if cast.class != "CastSkill" { return Err(format!("{} cast", cast.class)); }
    if !cast.buffs.is_empty() { return Err("CastSkill buff lists".into()); }
    cast_trigger_limit(cast, level)?;
    for k in cast.opts.keys() {
        if !CAST_OK.contains(&k.as_str()) && !matches!(k.as_str(), "_maxTriggerTime" | "_limitGlobalTriggerTime") && !(k == "_allowSpRecoveryWhenAffecting") && !(k == "_defaultModeIndex" && cast.opt_i64(k) <= 0) {
            return Err(format!("CastSkill {k}"));
        }
    }
    let abm = cast.opts.get("_attackBlackboardModeIndex").and_then(Value::as_i64).unwrap_or(0);
    let rim = cast.opts.get("_rangeIdModeIndex").and_then(Value::as_i64).unwrap_or(0);
    let bb = crate::skill::blackboard(&level["blackboard"]);
    if abm > 0 && bb.keys().any(|k| k.starts_with("attack@")) {
        return Err(format!("CastSkill _attackBlackboardModeIndex {abm} without a switch"));
    }
    if rim > 0 && level["rangeId"].as_str().is_some() {
        return Err(format!("CastSkill _rangeIdModeIndex {rim} without a switch"));
    }
    Ok(())
}

/// Compile the skill prefab of `skill_id` at level value `level` for
/// operator `char_id` (None: no operator, a mode switch refuses).
/// None: the prefab is not the CastSkill + ActiveBuffAbility shape.
pub fn compile(char_id: Option<&str>, prefab_id: &str, level: &Value) -> Option<Result<SkillPlan, String>> {
    if let Some(plan) = crate::operator_mode_buff_skill::compile(prefab_id, char_id, level) {
        return Some(plan);
    }
    if let Some(plan) = crate::operator_attack_cast::compile(prefab_id, level) {
        return Some(plan.map(|plan| SkillPlan {
            operator_attack_cast: Some(std::sync::Arc::new(plan)),
            switch_state: true,
            recover_sp_when_affecting: sp_recovery_asset(prefab_id),
            ..Default::default()
        }));
    }
    // P3 (11-19): a CastSkill + ActiveBuffAbility prefab that the native host
    // below compiles runs as its prefab says (switch_mode / restart FSM, Buff
    // templates, begin animation); the description-derived plans that follow
    // are only for the prefabs it refuses. B1 (PC rule-spec): saga / bpipe S3
    // on the literal hosts strike without the mode attack's pre-delay.
    if let Some(comps) = prefab(prefab_id) {
        if let Ok(mut plan) = compile_comps(char_id, comps, level) {
            plan.recover_sp_when_affecting = sp_recovery_asset(prefab_id);
            if plan.recover_sp_when_affecting.is_some() {
                return Some(Ok(plan));
            }
        }
    }
    if let Some(p)=crate::skill_other_modes::compile(level){return Some(p);}
    if let Some(p)=crate::skill_other_dependencies::compile(level){return Some(p);}
    if let Some(p)=crate::skill_other_remaining::compile(level){return Some(p);}
    if let Some(p)=crate::prefab_other_lz_tokens::compile(level){return Some(p);}
    if let Some(p)=crate::prefab_other_lz_attacks::compile(prefab_id,level){return Some(p);}
    if let Some(p)=crate::prefab_other_ak::compile(prefab_id,level){return Some(p);}
    if let Some(p)=crate::prefab_other_lz::compile(level){return Some(p.map(|mut p|{crate::prefab_other_lz_tokens::augment(&mut p,level);p}));}
    if let Some(p)=crate::target_skill::compile_text(prefab_id,level){return Some(p);}
    if let Some(comps)=prefab(prefab_id) {
    if let Some(plan) = crate::prefab_active_buff::compile(level, comps) {
        let mut p=SkillPlan { tv_core:crate::prefab_active_tv_core::compile(level),tv_attack:crate::prefab_active_tv_attack::compile(level),tv_support:crate::prefab_active_tv_support::compile(level),tv_tokens:crate::prefab_active_tv_tokens::compile(level), active_buff_text:Some(std::sync::Arc::new(plan)), infinite:level["duration"].as_f64().is_some_and(|v|v<=0.0), recover_sp_when_affecting:sp_recovery_asset(prefab_id), ..Default::default() };
        if p.tv_tokens.is_some() {p.summons=Some(std::sync::Arc::new(crate::crowd_summons::Plan::default()));}
        if p.active_buff_text.as_ref().and_then(|p|p.lp_core.as_ref()).and_then(|p|p.duration).is_some() {p.infinite=false;}
        if let Some(e)=p.active_buff_text.as_ref().and_then(|p|p.lp_support.as_ref()) {
            if e.kind==crate::prefab_active_lp_support::Kind::DeckRightmost {p.infinite=false;}
            if e.kind==crate::prefab_active_lp_support::Kind::TokenBuff {p.summons=Some(std::sync::Arc::new(crate::crowd_summons::Plan::default()));}
        }
        if let Some(e)=p.active_buff_text.as_ref().and_then(|p|p.lp_special.as_ref()) {
            let kind=match e.kind {crate::prefab_active_lp_special::Kind::TokenGuard=>Some(crate::crowd_summons::Kind::EphemeralMelee),crate::prefab_active_lp_special::Kind::Lure=>Some(crate::crowd_summons::Kind::Equipment),_=>None};
            if let Some(kind)=kind {p.summons=Some(std::sync::Arc::new(crate::crowd_summons::Plan{kind,deck_max_stack:1,..Default::default()}));}
        }
        if let Some(cast)=comps.iter().find(|c|c.class=="CastSkillWithSuspendable") {
            let bb=crate::skill::blackboard(&level["blackboard"]);
            let mut discarded=vec![];
            for raw in cast.buffs.get("_buffsWhenDiscard").into_iter().flatten() {
                match crate::component::bind_buff(raw,&|k|bb.get(&k.to_ascii_lowercase()).copied(),true,true) {
                    Ok(Some(buff))=>discarded.push(buff),Ok(None)=>{},
                    Err(why)=>return Some(Err(format!("CastSkillWithSuspendable discard {why}"))),
                }
            }
            p.discard=Some(discarded);
        }
        if p.active_buff_text.as_ref().and_then(|p|p.extra.as_ref()).is_some_and(|e|e.token()) {
            p.summons=Some(std::sync::Arc::new(crate::crowd_summons::Plan {kind:crate::crowd_summons::Kind::Equipment,..Default::default()}));
        }
        if p.active_buff_text.as_ref().and_then(|p|p.support.as_ref()).is_some_and(|e|e.kind==crate::prefab_active_support::Kind::Device) {
            p.summons=Some(std::sync::Arc::new(crate::crowd_summons::Plan {kind:crate::crowd_summons::Kind::Equipment,..Default::default()}));
        }
        if let Some(cast)=comps.iter().find(|c|matches!(c.class.as_str(),"CastSkill"|"CastSkillWithSuspendable")){match cast_trigger_limit(cast,level){Ok(limit)=>p.trigger_limit=limit,Err(e)=>return Some(Err(e))};}
        if p.active_buff_text.as_ref().is_some_and(|p|p.hunter.is_some()){p.summons=Some(std::sync::Arc::new(crate::crowd_summons::Plan{kind:crate::crowd_summons::Kind::Equipment,..Default::default()}));}
        if p.active_buff_text.as_ref().and_then(|p|p.recovery.as_ref()).is_some_and(|p|p.kind==crate::prefab_active_recovery::Kind::Drone){p.summons=Some(std::sync::Arc::new(crate::crowd_summons::Plan{kind:crate::crowd_summons::Kind::Equipment,..Default::default()}));}
        let bb=crate::skill::blackboard(&level["blackboard"]);
        if let Some(value)=bb.get("attack@sluggish") { p.hit_cc.on_hit.push(("sluggish".into(),Fp::from_data(*value))); }
        if let Some(field)=p.active_buff_text.as_ref().and_then(|p|p.field.as_ref()) {
            let kind=match field.kind {crate::prefab_active_field::Kind::Union=>Some(crate::crowd_summons::Kind::TacticalPoint),crate::prefab_active_field::Kind::Freeling=>Some(crate::crowd_summons::Kind::EphemeralMelee),_=>None};
            if let Some(kind)=kind {p.summons=Some(std::sync::Arc::new(crate::crowd_summons::Plan{kind,..Default::default()}));}
        }
        return Some(Ok(p));
    }
    }
    if let Some(plan) = crate::area_funnel::compile(level) {
        let infinite = matches!(&plan, crate::area_funnel::Plan { kind: crate::area_funnel::Kind::Gdglow2 | crate::area_funnel::Kind::Whitw2, .. });
        let discard = matches!(&plan, crate::area_funnel::Plan { kind: crate::area_funnel::Kind::Rockr | crate::area_funnel::Kind::Tmslot | crate::area_funnel::Kind::Whitw2, .. })
            .then_some(vec![]);
        return Some(Ok(SkillPlan {
            area_funnel: Some(std::sync::Arc::new(plan)),
            infinite,
            discard,
            recover_sp_when_affecting: Some(infinite),
            ..Default::default()
        }));
    }
    if let Some(plan) = crate::area_mode::compile(level) {
        let infinite = matches!(&plan, crate::area_mode::Plan::Siege { .. });
        return Some(Ok(SkillPlan {
            area_mode: Some(std::sync::Arc::new(plan)),
            infinite,
            recover_sp_when_affecting: Some(infinite),
            ..Default::default()
        }));
    }
    if let Some(plan) = crate::area_support::compile(level) {
        return Some(Ok(SkillPlan {
            area_support: Some(std::sync::Arc::new(plan)),
            recover_sp_when_affecting: Some(false),
            ..Default::default()
        }));
    }
    if let Some(plan) = crate::crowd_summons::compile(level).filter(|p| {
        matches!(
            p.kind,
            crate::crowd_summons::Kind::MedicalDrone
                | crate::crowd_summons::Kind::RadianGuard
                | crate::crowd_summons::Kind::RadianBullets
                | crate::crowd_summons::Kind::LingAttack
                | crate::crowd_summons::Kind::LingBurst
                | crate::crowd_summons::Kind::LingMerge
                | crate::crowd_summons::Kind::Mcnist
                | crate::crowd_summons::Kind::Necras
                | crate::crowd_summons::Kind::SvashS2
                | crate::crowd_summons::Kind::SvashS3
        )
    }) {
        return Some(Ok(SkillPlan {
            summons: Some(std::sync::Arc::new(plan)),
            recover_sp_when_affecting: Some(false),
            ..Default::default()
        }));
    }
    if let Some((summons, trap)) = crate::area_trap::compile(level) {
        return Some(Ok(SkillPlan {
            summons: Some(std::sync::Arc::new(summons)),
            area_trap: Some(std::sync::Arc::new(trap)),
            recover_sp_when_affecting: Some(false),
            ..Default::default()
        }));
    }
    if let Some(plan)=crate::area_defense::compile(level) {
        return Some(Ok(SkillPlan{area_defense:Some(std::sync::Arc::new(plan)),discard:Some(vec![]),recover_sp_when_affecting:Some(false),..Default::default()}));
    }
    if let Some(plan)=crate::area_lifetime::compile(level) {
        return Some(Ok(SkillPlan{area_lifetime:Some(std::sync::Arc::new(plan)),recover_sp_when_affecting:Some(false),..Default::default()}));
    }
    // A literal next-attack plan yields to the native ReplacementSkill host
    // when that host compiles the same skill: the native attack keeps its own
    // animation, projectile and per-spell timing (MultiRangedAttack /
    // MultiMeleeAttack); the literal plan delivers every hit at cast time.
    if let Some(plan) = crate::multi_target::compile(level).filter(|p| !p.next_attack || !crate::skill::native_next_attack(char_id, prefab_id, level)) {
        return Some(Ok(SkillPlan { multi_target: Some(std::sync::Arc::new(plan)), recover_sp_when_affecting: Some(false), ..Default::default() }));
    }
    if let Some(healing) = crate::healing_skill::compile(level) {
        let infinite = healing.mode.as_ref().is_some_and(|p| p.infinite);
        let trigger_limit = match healing.special.as_ref() {
            Some(crate::healing_special::Plan::Beam { uses, .. }) => Some((*uses, false)),
            _ => None,
        };
        return Some(Ok(SkillPlan {
            healing: Some(std::sync::Arc::new(healing)),
            infinite,
            trigger_limit,
            // Assumption: literal healing skills stop SP recovery while affecting
            // unless their authored BasicSkill asset explicitly permits it.
            recover_sp_when_affecting: Some(sp_recovery_asset(prefab_id).unwrap_or(false)),
            ..Default::default()
        }));
    }
    // This is the asset compiler. GameData::operator resolves level.prefabId
    // before calling it; raw-prefab tests may pass the explicit asset key.
    // [STUB AroundTargetRangedAttack] Retain serialized source inputs and
    // execute literal compound orbit effects through the ordinary skill host.
    if crate::skill::prefab_classes(prefab_id).is_some_and(|classes| classes.iter().any(|c| c == "AroundTargetRangedAttack")) {
        return Some(crate::prefab_around_target::compile(prefab_id, level));
    }
    //  L40-51: preserve event-selected action sources without
    // substituting a fabricated base list or owner preprocessing context.
    if crate::skill::prefab_classes(prefab_id).is_some_and(|classes| classes.iter().any(|c| c == crate::extra_projectile_inputs::CLASS)) {
        if let Some(plan)=crate::prefab_ranged_extra::compile(prefab_id,level){return Some(plan);}
        let reason = match crate::extra_projectile_inputs::load_skill(prefab_id) {
            Ok(plans) => format!("RangedExtra event selection loaded ({} objects); live base actions/ActionArray/Preprocess0600f683/RegisterActions06011714 Hosts pending", plans.len()),
            Err(e) => format!("RangedExtra event selection Host: {e}"),
        };
        return Some(Err(reason));
    }
    let Some(comps) = prefab(prefab_id) else {
        return crate::target_skill::compile(char_id, prefab_id, level);
    };
    Some(compile_comps(char_id, comps, level).and_then(|mut plan| {
        plan.recover_sp_when_affecting = sp_recovery_asset(prefab_id);
        if plan.recover_sp_when_affecting.is_none() {
            return Err(format!("missing BasicSkill SP recovery asset: {prefab_id}"));
        }
        Ok(plan)
    }))
}

/// Explicit zero/one fields from the native root Skill and Ability objects.
#[derive(serde::Deserialize)]
struct CastAsset {
    skill_class:Option<String>, ability_class:Option<String>, ability_path:Option<String>,
    wait_for_casting:Option<bool>, switch_state:Option<bool>,
    begin_anim:Option<bool>, begin_key:Option<String>, begin_key_down:Option<String>,
    error:Option<String>,
}
fn cast_asset(prefab_id:&str)->Result<&'static CastAsset,String>{
    #[derive(serde::Deserialize)]
    struct Assets { entries:BTreeMap<String,CastAsset> }
    static DATA:std::sync::OnceLock<Assets>=std::sync::OnceLock::new();
    let data=DATA.get_or_init(||serde_json::from_str(crate::rule_data_str!("skill_cast_lifecycle.json")).expect("native skill cast identities"));
    data.entries.get(prefab_id).or_else(||prefab_id.split_once('[').and_then(|(base,_)|data.entries.get(base)))
        .ok_or_else(||format!("{prefab_id}: native primary ability identity input missing"))
}

/// Bind source fields after every translation route, including literal plans.
/// No text-derived/default plan value may shadow an authored CastSkill field.
pub(crate) fn bind_cast_fields(plan:&mut SkillPlan,prefab_id:&str)->Result<(),String>{
    let e=cast_asset(prefab_id)?;
    if e.skill_class.is_none(){return Err(format!("{prefab_id}: native BasicSkill identity missing"));}
    if let Some(switch)=e.switch_state {
        plan.switch_state=switch;
        plan.begin_anim=e.begin_anim.ok_or_else(||format!("{prefab_id}: original _playSkillBeginAnim missing"))?;
        plan.begin_key=e.begin_key.clone().ok_or_else(||format!("{prefab_id}: original _beginAnim missing"))?;
        plan.begin_key_down=e.begin_key_down.clone().ok_or_else(||format!("{prefab_id}: original _beginAnimDown missing"))?;
    }
    if e.ability_class.as_deref()==Some("ActiveBuffAbility") {
        plan.wait_casting=e.wait_for_casting.ok_or_else(||format!("{prefab_id}: original _waitForCasting missing"))?;
    }
    plan.recover_sp_when_affecting=sp_recovery_asset(prefab_id);
    Ok(())
}

/// Exact primary component identity, including aliases to the authored root.
pub(crate) fn active_buff_cast_asset(prefab_id:&str)->Result<Option<&'static crate::active_buff_lifetime::Input>,String>{
    let e=cast_asset(prefab_id)?;
    if let Some(why)=&e.error{return Err(format!("{prefab_id}: {why}"));}
    if e.ability_class.as_deref()!=Some("ActiveBuffAbility"){return Ok(None);}
    let path=e.ability_path.as_deref().ok_or("ActiveBuff original component path missing")?;
    crate::active_buff_lifetime::find("skills",path,path).map(Some)
}

/// ActiveBuff wait iterators f6d6b0/f6d010; this checks class, not branch.
pub(crate) fn active_buff_fixed_yields_asset(prefab_id:&str)->Result<bool,String>{
    let e=cast_asset(prefab_id)?;
    if let Some(why)=&e.error{return Err(format!("{prefab_id}: {why}"));}
    if e.ability_class.as_deref()!=Some("ActiveBuffAbility"){return Ok(false);}
    match e.wait_for_casting {
        Some(_)=>Ok(true),
        None=>Err(format!("{prefab_id}: original _waitForCasting field missing")),
    }
}

/// Preserve the explicit zero/one field stripped by the scalar Comp format.
/// The data leaf is generated from original rule-spec skill bindings; getters
/// / in current81 define its flag meaning and +0x1c offset.
pub(crate) fn sp_recovery_asset(skill_id: &str) -> Option<bool> {
    #[derive(serde::Deserialize)]
    struct Entry { allow_sp_recovery_when_affecting: bool }
    #[derive(serde::Deserialize)]
    struct Assets { entries: BTreeMap<String, Entry> }
    static ASSETS: std::sync::OnceLock<Assets> = std::sync::OnceLock::new();
    let assets = ASSETS.get_or_init(|| serde_json::from_str(crate::rule_data_str!("skill_sp_recovery.json")).expect("SP recovery asset leaf"));
    assets.entries.get(skill_id)
        .or_else(|| skill_id.split_once('[').and_then(|(base, _)| assets.entries.get(base)))
        .map(|e| e.allow_sp_recovery_when_affecting)
}

/// P3 (11-19): a skill mode whose attack is a MultiMeleeAttack where the
/// Default attack is a MeleeAttack runs on the operator attack runtime's
/// multi-spell path (systems/combat.rs `spell_times`, the timing record's
/// `spells`), which hosts the event branch only: MultiMeleeAttack.DoSetData
///  / OnCastStart (rule-spec PC) spell 1 + m_additionalTimes
/// times, each on the next attack event (MultiEventListener, event 0x13)
/// when `_waitAttackEventForAllAttacks`. Ok(false): not such a mode.
/// Err: such a mode outside that path -- the timer branch (`_triggerDelta`),
/// a split / refreshed count, a post delay, a blackboard "times" (it
/// replaces `_additionalTimes`), or a timing record whose attack events are
/// not 1 + `_additionalTimes`.
fn multi_melee_mode(ch: &str, name: &str, ma: &crate::opprefab::ModeAttack, d: &crate::opprefab::ModeAttack, bb: &BTreeMap<String, f64>) -> Result<bool, String> {
    if !(ma.class == "MultiMeleeAttack" && d.class == "MeleeAttack") {
        return Ok(false);
    }
    let m = ma.multi.as_ref().ok_or("MultiMeleeAttack mode spell fields not extracted")?;
    if m.wait_all_attack_events != 1 || m.trigger_delta != 0.0 {
        return Err(format!("MultiMeleeAttack mode trigger delta {} (timer branch)", m.trigger_delta));
    }
    if m.split_damage != 0 || m.refresh_times_on_cast_start != 0 || m.min_post_delay != 0.0 || m.additional_times < 1 {
        return Err("MultiMeleeAttack mode split / refreshed count / post delay".into());
    }
    if bb.keys().any(|k| k.eq_ignore_ascii_case("attack@times")) {
        return Err("MultiMeleeAttack mode with a blackboard times".into());
    }
    let rec = crate::attack_timing::lookup(ch, name, "Attack").ok_or("MultiMeleeAttack mode timing not extracted")?;
    // A ThreePart playback records its later spells per part
    // (`three.spells`); a single clip records them flat (`spells`).
    let (n, back_ok) = match rec.three.as_ref() {
        Some(t) => (t.spells.len(), t.back_spells.as_ref().is_none_or(|b| b.len() == t.spells.len())
            && t.down_spells.as_ref().is_none_or(|d| d.len() == t.spells.len())),
        None => (rec.spells.len(), rec.back_spells.as_ref().is_none_or(|b| b.len() == rec.spells.len())),
    };
    if rec.refused.is_some() || n as i64 != m.additional_times || !back_ok {
        return Err(format!("MultiMeleeAttack mode timing: {n} later spell events for {} additional times", m.additional_times));
    }
    Ok(true)
}

fn compile_comps(char_id: Option<&str>, comps: &[Comp], level: &Value) -> Result<SkillPlan, String> {
    let channel=comps.iter().any(|c|c.class=="ThreePartChannelingAnimation");
    let sub_talent=comps.iter().any(|c|c.class=="SkillSubTalents");
    let root=comps.iter().find(|c|c.kind=="skill").ok_or("native skill root missing")?.path.as_str();
    for c in comps {
        if c.path!=root {
            if sub_talent {continue;}
            return Err(format!("unowned skill child {}",c.path));
        }
        match c.class.as_str(){
            "CastSkill"|"CastSkillWithSuspendable"|"ActiveBuffAbility"|"SelfSelector"|"BuffAfterAffecting"|"BuffDuringSkill"=>{},
            "ThreePartChannelingAnimation"=>{
                if let Some(why)=crate::component::channeling_animation_refusal(c){return Err(format!("ThreePartChannelingAnimation {why}"));}
                if c.opt_i64("_waitForAttachFinishEvent")!=0{return Err("channeling attach event Host pending".into());}
            },
            "SkillSubTalents" if c.opts.is_empty()=>{},
            other=>return Err(format!("skill sibling {other} Host pending")),
        }
    }
    // ActiveBuffAbility.get_isAffecting L41-58 reads both the
    // base cast state and its timer; the old skill-buff lifetime cannot
    // substitute for this behaviour's OnTick/StopAffect producers.
    for c in comps {
        if let Some(why) = crate::component::after_affecting_host_refusal(c) { return Err(why.into()); }
    }
    let cast = comps.iter().find(|c| c.class == "CastSkill" || c.class == "CastSkillWithSuspendable").ok_or("no CastSkill")?;
    let suspendable = cast.class == "CastSkillWithSuspendable";
    let trigger_limit = cast_trigger_limit(cast, level)?;
    let ab = comps.iter().find(|c| c.class == "ActiveBuffAbility").ok_or("no ActiveBuffAbility")?;
    if level["skillType"].as_i64().unwrap_or(0) == 0 || level["spData"]["spType"].as_i64() == Some(8) {
        return Err("passive skill".into());
    }
    if level["durationType"].as_i64().unwrap_or(0) != 0 {
        return Err(format!("durationType {}", level["durationType"]));
    }
    // duration <= 0: the skill never ends once cast (every such shipped
    // CastSkill + ActiveBuffAbility level says 持续时间无限, and its buffs
    // are INFINITY); the ability blackboard then carries no `duration`.
    let duration = level["duration"].as_f64().unwrap_or(0.0);
    let infinite = duration <= 0.0;
    // R2 CastSkillWithSuspendable (IsDiscardable, UseSkill
    // ): `_suspendableLimitedTimes` bounds the discards (-1 none)
    // and `_discardableInDoze` gates them; both only matter on a discard.
    if suspendable {
        if cast.opt_i64("_discardableInDoze") != 0 {
            return Err("CastSkillWithSuspendable _discardableInDoze".into());
        }
        if cast.buffs.keys().any(|k| k != "_buffsWhenDiscard") {
            return Err("CastSkillWithSuspendable buff lists".into());
        }
    } else if !cast.buffs.is_empty() {
        return Err("CastSkill buff lists".into());
    }
    for k in cast.opts.keys() {
        // IsDiscardable: `_suspendableLimitedTimes` < 0 never
        // limits; a bound compares BasicSkill.triggerCnt, which M1 does
        // not count for operator skills (every shipped value is -1).
        if suspendable && k == "_suspendableLimitedTimes" {
            if cast.opt_i64(k) >= 0 {
                return Err("CastSkillWithSuspendable _suspendableLimitedTimes >= 0".into());
            }
            continue;
        }
        if !CAST_OK.contains(&k.as_str()) && !matches!(k.as_str(), "_maxTriggerTime" | "_limitGlobalTriggerTime") && !(k == "_allowSpRecoveryWhenAffecting") && !(k == "_defaultModeIndex" && cast.opt_i64(k) <= 0) {
            return Err(format!("CastSkill {k}"));
        }
    }
    for (k, v) in &ab.opts {
        let self_sel = k == "_selector" && v["$ref"].as_str().is_some_and(|r| r.ends_with("#SelfSelector")) && comps.iter().any(|c| c.class == "SelfSelector" && c.opts.is_empty());
        if !ABILITY_OK.contains(&k.as_str()) && !self_sel {
            return Err(format!("ActiveBuffAbility {k}"));
        }
    }
    if comps.iter().any(|c| c.class == "SelfSelector") && !ab.opts.contains_key("_selector") {
        return Err("SelfSelector outside the ability".into());
    }
    if ab.buffs.keys().any(|k| k != "_buffs") {
        return Err("ActiveBuffAbility _passiveBuffs".into());
    }
    // Level blackboard, reads recorded.
    let bb: BTreeMap<String, f64> = crate::skill::blackboard(&level["blackboard"]);
    let reads: RefCell<BTreeSet<String>> = RefCell::new(BTreeSet::new());
    // The ability blackboard also holds the skill's `duration` (the level
    // `duration` field) 假设：
    //
    //), while 1737 of 1795 level blackboards
    // carry no `duration` key -- without it every such skill would end at
    // once; a level key of that name wins].
    let get = |k: &str| -> Option<f64> {
        let k = k.to_ascii_lowercase();
        let v = bb.get(&k).copied();
        if v.is_some() {
            reads.borrow_mut().insert(k);
            return v;
        }
        (k == "duration" && !infinite).then_some(duration)
    };
    if bb.contains_key("skill_max_trigger_time") { get("skill_max_trigger_time"); }
    let mut buffs = Vec::new();
    for b in ab.buffs.get("_buffs").into_iter().flatten() {
        if let Some(cb) = crate::component::bind_buff(b, &get, false, true).map_err(|e| format!("ActiveBuffAbility {e}"))? {
            if !channel && !cb.program.is_empty() {
                return Err(format!("buff {}: template {} (C3 program on a skill buff)", cb.key, b.template));
            }
            if !channel && (cb.abnormal != 0 || cb.abnormal_immune != 0) {
                return Err(format!("buff {}: abnormal flags on a skill buff", cb.key));
            }
            buffs.push(cb);
        }
    }
    if buffs.is_empty() {
        return Err("ActiveBuffAbility buffs have no effect".into());
    }
    // C20 (`2`): an instant skill. ActiveBuffAbility.
    // SetLifeTime (captured this round): the ability lifetime is
    // bb[duration] only with its blackboard-duration flag (+0x159), else 0,
    // then the max of its buffs' Buff.FetchDuration (an infinite buff ->
    // infinite). A level duration <= 0 whose buffs are all IMMEDIATELY
    // graph buffs (FetchDuration 0 假设：) is not affecting after the
    // spell (get_isAffecting ), so the skill ends at once: the
    // skill buff gets lifetime 0 (finishes at its first tick).
    let instant = infinite
        && buffs.iter().all(|b| b.life == Some(crate::fp::Fp::ZERO) && b.graph.is_some() && !b.limited_zero);
    let infinite = infinite && !instant;
    if infinite && buffs.iter().any(|b| b.life.is_some()) {
        return Err("ActiveBuffAbility finite buff in an infinite skill".into());
    }
    // R2 BuffDuringSkill (OnSkillStart / OnSkillEnd,
    // _ClearBuffs ): the buffs live from the skill start to its
    // end. Their graphs may only run SwitchMode / FinishBuffsById /
    // CreateBuff on the owner (sbell2 `sbell2_s[idle_effect]` swaps its idle
    // effect buff); other nodes refuse.
    let mut skill_start = Vec::new();
    if let Some(bd) = comps.iter().find(|c| c.class == "BuffDuringSkill") {
        if !bd.opts.is_empty() || bd.buffs.keys().any(|k| k != "_buffs") || !bd.nodes.is_empty() {
            return Err("BuffDuringSkill options".into());
        }
        for b in bd.buffs.get("_buffs").into_iter().flatten() {
            if let Some(mut cb) = crate::component::bind_buff(b, &get, false, true).map_err(|e| format!("BuffDuringSkill {e}"))? {
                if !b.strip_bb {retain_level_blackboard(&mut cb,&bb);}
                if !cb.program.is_empty() {
                    return Err(format!("BuffDuringSkill buff {}: template {} (C3 program)", cb.key, b.template));
                }
                if cb.abnormal != 0 || cb.abnormal_immune != 0 {
                    return Err(format!("BuffDuringSkill buff {}: abnormal flags", cb.key));
                }
                if let Some(g) = cb.graph.as_ref() {
                    use crate::nodes::{Op, Role};
                    let own = |r: &Role| matches!(r, Role::BuffOwner | Role::Target | Role::Source);
                    for (_, ops) in &g.events {
                        for op in ops {
                            match op {
                                Op::SwitchMode { .. } => return Err(format!("BuffDuringSkill buff {}: SwitchMode", cb.key)),
                                Op::FinishBuffsById { at, dec: None, .. } if own(at) => {}
                                Op::CreateBuff { owner, source: None, derived: false, .. } if own(owner) => {}
                                other => {
                                    let name = format!("{other:?}");
                                    return Err(format!("BuffDuringSkill buff {}: template node {}", cb.key, name.split([' ', '{', '(']).next().unwrap_or("")));
                                }
                            }
                        }
                    }
                }
                if infinite && cb.life.is_some() {
                    return Err(format!("BuffDuringSkill finite buff {} in an infinite skill", cb.key));
                }
                skill_start.push(cb);
            }
        }
    }
    let mut discard = None;
    if suspendable {
        let mut v = Vec::new();
        for b in cast.buffs.get("_buffsWhenDiscard").into_iter().flatten() {
            if let Some(cb) = crate::component::bind_buff(b, &get, false, true).map_err(|e| format!("CastSkillWithSuspendable _buffsWhenDiscard {e}"))? {
                v.push(cb);
            }
        }
        discard = Some(v);
    }
    let mut after = Vec::new();
    if let Some(ba) = comps.iter().find(|c| c.class == "BuffAfterAffecting") {
        if ba.opts.keys().any(|k| k != "_onlyCheckOnStopAffect") || ba.buffs.keys().any(|k| k != "_buffs") {
            return Err("BuffAfterAffecting options".into());
        }
        for b in ba.buffs.get("_buffs").into_iter().flatten() {
            if let Some(cb) = crate::component::bind_buff(b, &get, false, true).map_err(|e| format!("BuffAfterAffecting {e}"))? {
                if !cb.program.is_empty() || cb.graph.is_some() {
                    return Err(format!("BuffAfterAffecting buff {}: template", cb.key));
                }
                after.push(cb);
            }
        }
    }
    // `_checkBuffEarlyFinish`: the skill ends when its buffs finish early;
    // only buffs that never finish on their own are accepted with it.
    if ab.opt_i64("_checkBuffEarlyFinish") != 0 && buffs.iter().any(|b| b.life.is_some()) {
        return Err("ActiveBuffAbility _checkBuffEarlyFinish with a finite buff".into());
    }
    // Template graphs: SwitchMode on the owner only.
    let mut modes = Vec::new();
    let mut restart = false;
    for b in &buffs {
        let Some(g) = b.graph.as_ref() else { continue };
        for (_, ops) in &g.events {
            for op in ops {
                match op {
                    // TARGET / SOURCE: both the owner (DoOnSpellStart adds
                    // the buffs to the owner with the owner as source)
                    crate::nodes::Op::SwitchMode { at: crate::nodes::Role::Target | crate::nodes::Role::Source, mode, restart: r } => {
                        if *mode != 0 {
                            modes.push(*mode);
                        }
                        restart |= *r;
                    }
                    // C20: the cost change of an instant skill (fang S1
                    // `charge_cost`); compiled only with 2.
                    crate::nodes::Op::ModifyCost { .. } => {}
                    other => {
                        let name = format!("{other:?}");
                        return Err(format!("buff {}: template node {} on a skill buff", b.key, name.split([' ', '{', '(']).next().unwrap_or("")));
                    }
                }
            }
        }
    }
    modes.sort_unstable();
    modes.dedup();
    if modes.len() > 1 {
        return Err("buffs switch into more than one mode".into());
    }
    let mut plan = SkillPlan { trigger_limit, buffs, restart, after, infinite, skill_start, discard, ..Default::default() };
    if sub_talent {plan.sub_talent_comps=comps.iter().filter(|c|c.path!=root).cloned().collect();}
    plan.switch_state = cast.opt_i64("_switchToState") != 0;
    plan.wait_casting = ab.opt_i64("_waitForCasting") != 0;
    plan.begin_anim = cast.opt_i64("_playSkillBeginAnim") != 0;
    plan.begin_key = cast.opts.get("_beginAnim").and_then(Value::as_str).unwrap_or("").to_string();
    plan.begin_key_down = cast.opts.get("_beginAnimDown").and_then(Value::as_str).unwrap_or("").to_string();
    let abm = cast.opts.get("_attackBlackboardModeIndex").and_then(Value::as_i64).unwrap_or(0);
    let rim = cast.opts.get("_rangeIdModeIndex").and_then(Value::as_i64).unwrap_or(0);
    // Mode switched into.
    let mut mode_attack_buffs: Vec<String> = Vec::new();
    let default_attack = char_id.and_then(crate::opprefab::default_mode);
    if let Some(&m) = modes.first() {
        let Some(ch) = char_id else { return Err("SwitchMode without the operator prefab".into()) };
        let names = crate::opcomp::data().modes.get(ch).ok_or("operator _modes not extracted")?;
        let name = names.get(m as usize).ok_or_else(|| format!("SwitchMode {m} outside _modes"))?.clone();
        if let Some(o) = crate::opcomp::data().mode_others.get(ch).and_then(|x| x.get(&name)) {
            return Err(format!("mode objects {}", o[0].split(':').nth(1).unwrap_or("")));
        }
        let ma = crate::opprefab::modes(ch).and_then(|x| x.get(&name)).ok_or_else(|| format!("mode {name} attack not extracted"))?;
        let d = default_attack.ok_or("Default mode attack not extracted")?;
        let same = ma.class == d.class && ma.combat_class == d.combat_class && ma.combat_damage_type == d.combat_damage_type && ma.selector == d.selector && ma.trait_atk_scale == d.trait_atk_scale;
        // C10-O: the selector may differ only by the all-blocked limit.
        let sel_ok = (ma.limit_target_num, ma.max_num, ma.limited_to_block_cnt, ma.allow_zero_block_cnt_limit) == (d.limit_target_num, d.max_num, d.limited_to_block_cnt, d.allow_zero_block_cnt_limit) || (ma.all_blocked() && d.single());
        // [STUB RangedHeal] A single-target healing mode selects injured
        // allies instead of enemies. The ordinary heal host executes it.
        let heal_mode = ma.class == "RangedHeal" && ma.combat_class.is_empty()
            && ma.selector == "AdvancedSelector" && ma.single();
        let empty_mode=matches!(ma.class.as_str(),""|"EmptyAbility"|"EmptyActiveAbility")&&ma.combat_class.is_empty()&&ma.selector.is_empty();
        // P3 (11-19): a MultiMeleeAttack mode over a MeleeAttack Default.
        let multi_melee = multi_melee_mode(ch, &name, ma, d, &bb)?;
        let same = same || (multi_melee && ma.combat_class == d.combat_class && ma.combat_damage_type == d.combat_damage_type && ma.selector == d.selector && ma.trait_atk_scale == d.trait_atk_scale);
        if (!same || !sel_ok) && !heal_mode && !empty_mode {
            return Err("mode attack differs from the Default attack".into());
        }
        if abm >= 0 && abm != i64::from(m) && bb.keys().any(|k| k.starts_with("attack@")) {
            return Err(format!("CastSkill _attackBlackboardModeIndex {abm} is not the skill mode {m}"));
        }
        if rim >= 0 && rim != i64::from(m) && level["rangeId"].as_str().is_some() {
            return Err(format!("CastSkill _rangeIdModeIndex {rim} is not the skill mode {m}"));
        }
        // C10-O: the skill mode attack's `_activeBuffs` are run from the
        // attack blackboard (opskillcc.rs names); the Default mode's are the
        // trait's, not the skill's.
        if ma.active_buffs != d.active_buffs {
            mode_attack_buffs = ma.active_buffs.clone();
        }
        plan.mode = Some((m, name));
    } else {
        if abm > 0 && bb.keys().any(|k| k.starts_with("attack@")) {
            return Err(format!("CastSkill _attackBlackboardModeIndex {abm} without a switch"));
        }
        if rim > 0 && level["rangeId"].as_str().is_some() {
            return Err(format!("CastSkill _rangeIdModeIndex {rim} without a switch"));
        }
    }
    // Attack blackboard. R2: the atk scale is the attack blackboard entry
    // the attack in effect names by `_atkScaleKey` (AbstractBasicAttack;
    // sbell2 S2 mode attack "atk_scale_s2"), the Default attack's when the
    // skill switches into no mode.
    let scale_key = match (plan.mode.as_ref(), char_id) {
        (Some((_, name)), Some(ch)) => crate::opprefab::modes(ch).and_then(|x| x.get(name)).map(|m| m.scale_key().to_ascii_lowercase()),
        (None, _) => default_attack.map(|m| m.scale_key().to_ascii_lowercase()),
        _ => None,
    }
    .unwrap_or_else(|| "atk_scale".to_string());
    // P3 (11-19): templated `_activeBuffs` of the skill mode attack.
    // AbilityStandard.OnCastOnTarget (PC rule-spec) adds them with
    // Entity.AddBuff(.., ability blackboard) -- the attack blackboard,
    // i.e. the level's `attack@` keys (CastSkill _attackBlackboardModeIndex).
    let mut hit_reads: BTreeSet<String> = BTreeSet::new();
    if mode_attack_buffs.iter().any(|b| b.starts_with('!')) {
        let (Some(ch), Some((_, name))) = (char_id, plan.mode.as_ref()) else { return Err("mode attack _activeBuffs without a mode".into()) };
        let ma = crate::opprefab::modes(ch).and_then(|x| x.get(name)).ok_or("mode attack not extracted")?;
        if ma.active_buff_data.len() != ma.active_buffs.len() {
            return Err("mode attack _activeBuffs data not extracted".into());
        }
        let mut plain = Vec::new();
        for (n, raw) in ma.active_buffs.iter().zip(&ma.active_buff_data) {
            if !n.starts_with('!') {
                plain.push(n.clone());
                continue;
            }
            let seen: RefCell<BTreeSet<String>> = RefCell::new(BTreeSet::new());
            let attack_bb = |k: &str| -> Option<f64> {
                let key = format!("attack@{}", k.to_ascii_lowercase());
                let v = bb.get(&key).copied();
                if v.is_some() {
                    seen.borrow_mut().insert(key);
                }
                v
            };
            let pb = crate::prefab::buff_of(raw);
            if let Some(cb) = crate::component::bind_buff(&pb, &attack_bb, false, true).map_err(|e| format!("mode attack _activeBuffs {e}"))? {
                if cb.graph.is_none() {
                    return Err(format!("mode attack _activeBuffs buff {}: no graph", cb.key));
                }
                plan.hit_buffs.push(cb);
            }
            hit_reads.extend(seen.into_inner());
        }
        mode_attack_buffs = plain;
    }
    let mut am = AttackMod { scale: Fp::ONE, times: 1, max_target: 1, dtype: None };
    let mut any = false;
    let mut cc_keys: Vec<&str> = Vec::new();
    // P3 (11-19): this host does not run the talent blackboard override
    // (BattleDataConverter.OverrideTalentBlackboardIfExist writes
    // `talent@` keys into the `_applyBlackboardBySkill` talent's blackboard),
    // so it refuses them instead of compiling a plan that would drop them.
    // B1 s4 (PC rule-spec): shwaz S3 talent@prob compiled here, was refused
    // later in data.rs (talent_blackboard_override) and never cast (device
    // skill_start 2732). Lift when the override is hosted. The one key
    // hosted today is Dagda's talent@prob, overridden by the literal Dagda
    // global aura (talent_global_aura Kind::Dagda; data.rs literal_override
    // still checks that the aura is the live taker).
    const HOSTED_TALENT_KEYS: &[(&str, &str)] = &[("char_157_dagda", "talent@prob")];
    let unhosted: Vec<&str> = bb.keys().filter(|k| k.starts_with("talent@") && !HOSTED_TALENT_KEYS.contains(&(char_id.unwrap_or(""), k.as_str()))).map(String::as_str).collect();
    if !unhosted.is_empty() {
        return Err(format!("talent@ keys {}: talent blackboard override (OverrideTalentBlackboardIfExist 0x06013048) not hosted", unhosted.join(",")));
    }
    for (k, v) in &bb {
        // R2: `talent@` keys belong to the `_applyBlackboardBySkill` talent
        // (data.rs), not to an object of this prefab.
        if k.starts_with("talent@") {
            plan.talent_keys.push(k.clone());
            reads.borrow_mut().insert(k.clone());
            continue;
        }
        let Some(a) = k.strip_prefix("attack@") else { continue };
        match a {
            a if a == scale_key => am.scale = Fp::from_data(*v),
            "times" => am.times = v.max(1.0) as u32,
            "max_target" => am.max_target = v.max(1.0) as u32,
            "stun" | "sluggish" => {
                cc_keys.push(k.as_str());
                continue;
            }
            _ if hit_reads.contains(k.as_str()) => {
                reads.borrow_mut().insert(k.clone());
                continue;
            }
            _ => return Err(format!("attack blackboard key {a}")),
        }
        any = true;
        reads.borrow_mut().insert(k.clone());
    }
    if any {
        plan.attack = Some(am);
    }
    if !cc_keys.is_empty() || !mode_attack_buffs.is_empty() {
        let src = crate::skill::CcSrc { attack: &[], mode_attack: &mode_attack_buffs, after: &[] };
        let (h, used) = crate::skill::cc_plan(&bb, &cc_keys, duration, &src).ok_or("attack blackboard crowd control does not match the mode attack _activeBuffs")?;
        reads.borrow_mut().extend(used);
        plan.hit_cc = h;
    }
    let reads = reads.into_inner();
    // P3 (11-19): display values. A key no compiled object reads is let
    // through only when it is listed here with its evidence and the
    // description shows it as a placeholder (`{k}` / `{k:...}`). Being shown
    // in the description is not enough: talent_scale / talent_mult /
    // scale_delta_to_one (franka, sophia, acfend, vodfox,...) are shown and
    // are read by name by talent code, not by an object of this prefab.
    //  - char_362_saga `value` (S3: 20 = the periodic_cost total, cost 1 per
    //    1 s for 20 s; the cost itself is read through `cost`). 假设: no
    //    native class reads `value` by name.
    // Audit list: P3 b1/literal-census.md (audit_display_only_keys).
    const DISPLAY_KEYS: &[(&str, &str)] = &[("char_362_saga", "value")];
    let desc = level["description"].as_str().unwrap_or("");
    let shown = |k: &str| desc.contains(&format!("{{{k}}}")) || desc.contains(&format!("{{{k}:"));
    let display = |k: &str| shown(k) && DISPLAY_KEYS.contains(&(char_id.unwrap_or(""), k));
    if let Some(k) = bb.keys().find(|k| !reads.contains(*k) && !channel && !display(k)) {
        return Err(format!("blackboard {k} read by no compiled object"));
    }
    plan.display_keys = bb.keys().filter(|k| !reads.contains(*k) && !channel).cloned().collect();
    let probe = [CAbility { skill_inactive: false, toggle_group: None, alias: String::new(), selector: None, path: String::new(), class: "ActiveBuffAbility".into(), kind: CKind::Passive { buffs: plan.buffs.clone() }, talent: false, mode: None }];
    plan.text_diff = crate::opcomp::text_check(level, &probe, &reads);
    Ok(plan)
}

/// Audit helper: the display-only keys the native host lets through for a
/// prefab it compiles (None: no prefab entry or refused).
#[cfg(all(test, feature = "repo-tests"))]
pub(crate) fn native_display_keys(char_id: Option<&str>, prefab_id: &str, level: &Value) -> Option<Vec<String>> {
    compile_comps(char_id, prefab(prefab_id)?, level).ok().map(|p| p.display_keys)
}

/// Audit helper: what the native CastSkill + ActiveBuffAbility host says
/// about a prefab, bypassing every literal text plan.
#[cfg(all(test, feature = "repo-tests"))]
pub(crate) fn native_probe(char_id: Option<&str>, prefab_id: &str, level: &Value) -> String {
    let Some(comps) = prefab(prefab_id) else { return "no CastSkill+ActiveBuffAbility prefab entry".into() };
    match compile_comps(char_id, comps, level) {
        Ok(p) => format!("OK mode={:?} restart={} buffs={:?} attack={:?} infinite={}", p.mode, p.restart,
            p.buffs.iter().map(|b| b.key.clone()).collect::<Vec<_>>(), p.attack, p.infinite),
        Err(e) => format!("ERR {e}"),
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn limited_cast_reads_authored_count_and_rejects_invalid_values() {
        let cast = prefab("skchr_susuro_2").unwrap().iter().find(|c|c.class=="CastSkill").unwrap();
        let lv = |n| json!({"blackboard":[{"key":"skill_max_trigger_time","value":n}]});
        assert_eq!(cast_trigger_limit(cast, &lv(2.0)).unwrap(), Some((2,true)));
        assert_eq!(cast_trigger_limit(cast, &lv(1.0)).unwrap(), Some((1,true)));
        assert!(cast_trigger_limit(cast, &lv(1.5)).is_err());
        assert!(cast_trigger_limit(cast, &lv(-2.0)).is_err());
    }
}
