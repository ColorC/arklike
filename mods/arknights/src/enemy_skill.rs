//! Enemy skills (C4), classified like operator skills: by the skill entry's
//! blackboard shape, the prefab ability class under `Skills/<prefabKey>`
//! (`data/unit_prefabs.json`) and the handbook text -- never by enemy id.
//!
//! | family | shape | backend |
//! |---|---|---|
//! | `anim_only` | one EmptyAnimatedAbility, no buffs / actions, triggers only AlwaysTrigger | `EnemySkillAnimOnly` |
//! | `next_attack_stun` | Melee/RangedAttack whose only active buff is `stun` (loadFromDB), bb {stun}, spCost N > 0, handbook "下一次攻击会晕眩目标" / "数次攻击后晕眩我方单位" | `EnemySkillNextAttackStun` |
//! | `next_attack_buff` | same charging shape with one non-stun loadFromDB row (e.g. `e2c_cold` + bb `freeze`), handbook "对目标施加..." | `EnemySkillNextAttackBuff` |
//! | `cooldown_self_buff` (C8) | EnemySkill + one dormant EmptyAnimatedAbility + BuffAfterAffecting (+ AlwaysTrigger), spCost 0, cooldown > 0 | `EnemySkillCooldownSelfBuff` |
//! | `active_buff_cooldown` (T07a) | EnemySkill + ActiveBuffAbility + SelfSelector/SelectorTrigger, spCost 0, cooldown > 0 | `EnemySkillActiveBuff` |
//!
//! Anything else stays refused (`EnemySkill`, detail names the prefabKey).

use crate::data::EnemyTemplate;
use crate::fp::Fp;
use serde_json::Value;

/// C22: one EmptyAnimatedAbility skill record of `data/enemy_skill_timing.json`
/// (`tools/extract_enemy_skill_timing.py`).
#[derive(Clone, Debug, serde::Deserialize)]
pub struct SkillTimingRec {
    pub anim_key: String,
    pub wait_event: bool,
    pub pre_delay: f64,
    pub escape_time: f64,
    pub cooldown: f64,
    pub cooldown_key: String,
    pub max_anim_scale: f64,
    pub time_mode: i64,
    pub affected_by_slow_down: bool,
    pub allow_no_target: bool,
    pub clip: Option<f64>,
    pub event: Option<f64>,
    pub refused: Option<String>,
}

#[derive(serde::Deserialize)]
struct SkillTimingFile {
    skills: std::collections::BTreeMap<String, SkillTimingRec>,
}


/// C22: the timing record of the skill ability at bindings path `path`.
pub fn skill_timing(path: &str) -> Option<&'static SkillTimingRec> {
    static D: std::sync::OnceLock<std::collections::BTreeMap<String, SkillTimingRec>> = std::sync::OnceLock::new();
    D.get_or_init(|| serde_json::from_str::<SkillTimingFile>(crate::rule_data_str!("enemy_skill_timing.json")).expect("enemy_skill_timing.json").skills).get(path)
}

#[derive(Clone, Debug)]
pub enum EnemySkillImpl {
    CastingBuff { plan: std::sync::Arc<crate::enemy_casting_buff::Plan> },
    /// Presentation only: no battle effect.
    AnimOnly { prefab_key: String, anim: String },
    /// Every normal attack adds 1 SP; at spCost the next attack also stuns
    /// the target for `stun` seconds and the SP resets.
    /// Every normal attack adds 1 SP; at spCost the next attack also applies
    /// the skill ability's single `_activeBuffs` row to the target. `stun`
    /// keeps the historical abnormal-buff spec; any other row is bound from
    /// the buff database with the skill blackboard (T09b).
    NextAttackStun { prefab_key: String, sp_cost: Fp, stun: Fp, anim: String },
    /// T09b: same charging rule, but the single `_activeBuffs` row is not
    /// `stun` (e.g. `e2c_cold` with bb `freeze`): the row is bound once from
    /// the buff database and applied on the charged attack.
    NextAttackBuff { prefab_key: String, sp_cost: Fp, buff: crate::component::CBuff, anim: String },
    /// C8: EnemySkill.CheckAvailable on its cooldown (initCooldown first,
    /// cooldown after each cast), AlwaysTrigger; the cast plays the dormant
    /// EmptyAnimatedAbility and BuffAfterAffecting adds `buffs` to the owner
    /// (source owner, skill blackboard). `max_trigger` < 0: unlimited.
    CooldownSelfBuff { prefab_key: String, cooldown: Fp, init_cooldown: Fp, max_trigger: i64, ignore_silence: bool, buffs: Vec<crate::component::CBuff>, anim: String },
    /// T07a: EnemySkill + ActiveBuffAbility - with a
    /// SelfSelector/SelectorTrigger (always satisfied): the cooldown skill
    /// casts and `ActiveBuffAbility.DoOnSpellStart ` adds the
    /// ability's `_buffs` to the owner (source owner, ability blackboard),
    /// tracked; `StopAffect ` removes that list at the ability's
    /// lifetime. T13b restores SetLifeTime from original flags and
    /// BuffData. ds5 ACTIVE_BUFF_SPELL restores the spell leaf/timer write;
    /// the outer cast/Attach/OnTick/Stop remains explicitly refused. A-6903
    /// stays open, and neither lifetime nor held expiry is isAffecting.
    ActiveBuffCooldown { prefab_key: String, cooldown: Fp, init_cooldown: Fp, max_trigger: i64, ignore_silence: bool, buffs: Vec<crate::component::CBuff>, life: Option<Fp>, native_spell: Option<crate::active_buff::Plan> },
    /// C22 (`1`): cast by a TriggerEnemySkill node through the
    /// state machine; the cast and its BuffToOwner objects are the
    /// component plan's SkillCast / CastBuff entries (component.rs).
    TriggeredCast { prefab_key: String },
    /// T10a: a `skills` entry whose `prefabKey` names no `EnemySkill`
    /// object in the enemy prefab. `Enemy._AssignSkill ` iterates
    /// the prefab's EnemySkill objects and looks the row up by `skillKey`
    /// (`EnemySkill.set_isEnabled(false)` when absent, L178-182): an entry
    /// without an object never gets an instance, so it has no effect.
    Disabled { prefab_key: String },
    /// T10a: EnemySkill on its cooldown whose trigger (`SelectorTrigger`
    ///  / `AlwaysTrigger`) casts a real child ability
    /// (EnemySkill.CastToTarget -> AbilityStandard.CastToTarget
    /// ): the ability applies its `_activeBuffs` to the target
    /// (OnCastOnTarget ) and its damage packet (projectile
    /// `_projectileKey` or a direct `_damageType` x `_atkScale` packet).
    CooldownCast {
        prefab_key: String,
        cooldown: Fp,
        /// `EnemySkill.Init L61-74`: the timer's first period.
        init_cooldown: Fp,
        max_trigger: i64,
        ignore_silence: bool,
        anim: String,
        /// `SelectorTrigger` selector; None = `AlwaysTrigger`.
        trigger_selector: Option<std::sync::Arc<crate::selector_runtime::SelectorSpec>>,
        /// `SelectorTrigger.Search L78`: the raw `_minTargetNum`
        /// (+0x24) comparison (no lower clamp).
        min_targets: i64,
        /// `SelectorTrigger` search ticker period in fixed frames:
        /// ctor `` seeds `CompoundPeriodicTicker(3, false)`, and
        /// `Reset ` replaces it with `_overrideSearchTargetTick`
        /// (+0x28) when that is >= 0.
        search_tick_frames: u8,
        /// The ability's own `_selector` (`_selectTargetSource` 1); None: the
        /// trigger's target (`_selectTargetSource` 2) or the owner.
        ability_selector: Option<std::sync::Arc<crate::selector_runtime::SelectorSpec>>,
        buffs: Vec<crate::component::CBuff>,
        damage: Option<(crate::data::DamageType, Fp)>,
        projectile: Option<String>,
        projectile_extra: Option<std::sync::Arc<crate::projectile_stop_buffs::Plan>>,
        /// `RangedAttack._useCachedAtkOnly` (+0x242): the packet takes the
        /// launch-time `Entity.atk` (`ApplyCacheAtkDamageFromProjectile
        /// `) instead of the hit-time one (`NewDamageNode
        /// ` L45-49).
        cached_atk_only: bool,
        pre_delay: Fp,
                /// The native behaviour is OnTick, not OnCastFinish.
        after: Vec<crate::component::CBuff>,
    },
    /// T11b: `AbilityRandomGroup` as the EnemySkill's child ability
    /// (`enemy_2036_syshop/Skills/Spray`, `level_rogue2_ev-4/ev-5`).
    /// `CastToTarget` L43-76 registers the finish callback, picks
    /// one child with `_GetAbilityInternal` (mode 0 ->
    /// `_SelectAbilityForRandom` L55-70: one
    /// `BattleController.randomImp.Range(0, _period)` draw, then that child),
    /// casts the child on the target (`Ability.CastToTarget` virtual hook), then
    /// starts its own cast and resets its own cooldown (`ResetCooldown(false)`,
    /// virtual hook with 0). `DoAttach` attaches every child;
    /// `OnCastEnd` L33-49 interrupts the children on an interrupt
    /// (reason 1) and resets every child's cooldown when
    /// `_clearInternalCooldownWhenFinish`.
    CooldownRandomCast {
        prefab_key: String,
        cooldown: Fp,
        init_cooldown: Fp,
        max_trigger: i64,
        ignore_silence: bool,
        search_tick_frames: u8,
        /// The group's own `_trigger` (AlwaysTrigger here) and its selector.
        trigger_selector: Option<std::sync::Arc<crate::selector_runtime::SelectorSpec>>,
        min_targets: i64,
        children: Vec<RandomCastChild>,
        /// `EnemySkill.m_spCost` (+0x3c): CheckAvailable L47-83
        /// needs both a ready timer and `owner.get_sp >= spCost`;
        /// `CastToTarget` L52-60
        /// spends it with `TryReduceSp` (a `Modifier.NewSp(-spCost)`
        /// applied to the owner). Zero cost does not bypass the timer.
        sp_cost: Fp,
    },
}

/// T11b: one `_abilities` member of an `AbilityRandomGroup`.
#[derive(Clone, Debug)]
pub struct RandomCastChild {
    /// The child's own `_selector` (`AnimatedActionToTargetAbility`
    /// `_selectTargetSource` 1).
    pub ability_selector: Option<std::sync::Arc<crate::selector_runtime::SelectorSpec>>,
    /// `_activeBuffs`: AbilityStandard.OnCastOnTarget applies them
    /// to every selected target (source owner, the skill blackboard).
    pub buffs: Vec<crate::component::CBuff>,
    /// `_preDelay` (`AbilityStandard._DoCast` waits it before the spell).
    pub pre_delay: Fp,
}

impl EnemySkillImpl {
    /// EnemySkill.Init L60-76 is shared by all cooldown families.
    /// RandomGroup used to discard this already-bound parameter at spawn.
    pub(crate) fn initial_cooldown(&self, restored: bool) -> Fp {
        match self {
            Self::CastingBuff { plan } => plan.init_cooldown,
            Self::CooldownSelfBuff { init_cooldown, .. }
            | Self::ActiveBuffCooldown { init_cooldown, .. }
            | Self::CooldownCast { init_cooldown, .. } => *init_cooldown,
            Self::CooldownRandomCast { init_cooldown, .. } if restored => *init_cooldown,
            _ => Fp::ZERO,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            EnemySkillImpl::CastingBuff { .. } => "casting_buff",
            EnemySkillImpl::AnimOnly { .. } => "anim_only",
            EnemySkillImpl::NextAttackStun { .. } => "next_attack_stun",
            EnemySkillImpl::NextAttackBuff { .. } => "next_attack_buff",
            EnemySkillImpl::CooldownSelfBuff { .. } => "cooldown_self_buff",
            EnemySkillImpl::ActiveBuffCooldown { .. } => "active_buff_cooldown",
            EnemySkillImpl::TriggeredCast { .. } => "triggered_cast",
            EnemySkillImpl::CooldownCast { .. } => "cooldown_cast",
            EnemySkillImpl::CooldownRandomCast { .. } => "cooldown_random_cast",
            EnemySkillImpl::Disabled { .. } => "disabled_no_prefab",
        }
    }
}

///  L39-43: every negative limit is unlimited; zero is exhausted
/// at Init's count 0. The native count field is signed int32, not unsigned.
pub(crate) fn is_used_up(limit: i64, count: u32, restored: bool) -> bool {
    let count = if restored { i64::from(count as i32) } else { i64::from(count) };
    limit >= 0 && limit <= count
}

///  L35 / L39-43: ctor default -1 does not authorize
/// normalizing an explicitly serialized zero (or another negative value).
fn max_trigger_of(es: &crate::prefab::Comp) -> i64 {
    let mt = es.opts.get("_maxTriggerTime").and_then(Value::as_i64).unwrap_or(-1);
    { mt }
}

const CAST_ABILITY_OPTIONS: &[&str] = &[
    "_activeBuffs", "_affectedBySlowDown", "_allowNoTarget", "_alwaysIncludeTarget", "_alwaysPutIncludeTargetFirst",
    "_animKey", "_atkScale", "_atkScaleKey", "_attachPassiveBuffsOnDummy", "_attackType", "_cooldown", "_cooldownKey",
    "_damageType", "_deliveryParaWhenReplaceActionNode", "_downAnimKey", "_downEndAnimKey", "_elementDamageType",
    "_endAnimKey", "_epDamageRatio", "_escapeTime", "_extraDamageType", "_faceToDefault", "_faceToFirstCastTarget",
    "_faceToFront", "_faceToTarget", "_forceAsDmgOrHealAbility", "_forceFaceToDirection", "_ignoreIfOwnerDead",
    "_ignorePalsyInterrupt", "_interruptAbilityOnDetach", "_interuptIfTargetDead", "_maxAnimScale", "_metadata",
    "_onlyPlayEndAnimWhenIsLastAbility", "_preDelay", "_resetCdStrategy", "_selectTargetSource", "_selectTargetTiming",
    "_selector", "_timeMode", "_upAnimKey", "_upEndAnimKey", "_useDynamicAttackType", "_waitForAttackEvent", "m_Enabled",
];
const CAST_ATTACK_EXTRA_OPTIONS: &[&str] = &[
    "_actions", "_projectileKey", "_projectileDestination", "_emitToInputPosWhenTargetIsInvalid",
    "_emitToInputRootTileWhenTargetIsInvalid", "_extraProjectileKeys", "_useCachedAtkOnly", "_transferSource",
    "_notClearProjectileWhenCastEnd", "_fireCreateProjectileEvent", "_fireAttackFinishWhenProjectileInvalid",
    "_minPostDelayWhenProjectileInvalid", "_waitForAnimEndWhenProjectileInvalid", "_waitForProjectileInvalid",
    "_mountGroup", "_mountPointType", "_useMountGroup",
];
const SELECTOR_CLASSES: &[&str] = &[
    "AdvancedSelector", "AdvancedSelectorWithTagAndBuffKey", "SecondaryFilterAdvancedSelector",
    "AdvancedSelectorWithTileHeightType", "EnemyHostSelector",
];

fn selector_ref(path: &str, class: &str) -> serde_json::Value {
    serde_json::json!({ "$ref": format!("{path}#{class}") })
}

/// T10a: the cooldown enemy-skill cast shape (see `CooldownCast`).
fn classify_cooldown_cast(
    t: &EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    key: String,
    board: Vec<(String, f64)>,
    ability: &crate::prefab::Comp,
    obj: &[&crate::prefab::Comp],
    cooldown: f64,
    row_init_cooldown: f64,
) -> Result<EnemySkillImpl, &'static str> {
    // T11a: `data.cooldown` 0 is a real zero period (`PeriodicTimer.Reset(0)`
    // is ready at once), not "no cooldown": enemy_1073_dscout/Awake has
    // cooldown 0 with `_maxTriggerTime` 1 and casts exactly once. A negative

    // `65536` restores the `<= 0` refusal.
    if cooldown < 0.0 {
        return Err("cast+no_cooldown");
    }
    let es = obj.iter().find(|c| c.class == "EnemySkill").ok_or("cast+no_enemy_skill")?;
    for (k, v) in &es.opts {
        let on = v.as_f64().map(|x| x != 0.0).unwrap_or(!v.is_null());
        if on && !matches!(k.as_str(), "_familyMask" | "_trigger" | "_maxTriggerTime" | "_ignoreSilence"
            | "_immuneStunWhenAffecting" | "_resetCdWaitFirstPeriod" | "_overwriteInitCooldown" | "_addEnemyIdToSignalId") {
            return Err("cast+enemy_skill_option");
        }
    }
    if es.opt_i64("_castLikeAttack") != 0 || es.opt_i64("_checkParentActive") != 0 || es.opt_i64("_resetMainAbilityCdWhenCastEnd") != 0 {
        return Err("cast+enemy_skill_option");
    }

    // taken away again -- a `BuffAfterAffecting` on the cast ability and the
    // dynamic attack type refuse as in T10b.
    {}
    // The skill object's own components decide the cast: only the
    // EnemySkill, its trigger, its child ability and the selector / range
    // objects are carried. A behaviour such as BuffDuringCastingFixed or
    // BuffToOwner would add its own effect during the cast, so the skill
    // refuses instead of dropping it.
    let mut root_ok = |c: &crate::prefab::Comp| {
        matches!(c.class.as_str(), "EnemySkill" | "SelectorTrigger" | "AlwaysTrigger" | "MeleeAttack" | "RangedAttack" | "AnimatedActionToTargetAbility" | "BuffAfterAffecting")
            || SELECTOR_CLASSES.contains(&c.class.as_str())
            || matches!(c.class.as_str(), "GlobalRange" | "CircleRange" | "AutoLoadBoxRange" | "ConstBoxRange")
            || crate::component::is_presentation(&c.class)
    };
    if obj.iter().any(|c| c.path == es.path && !root_ok(c)) {
        return Err("cast+skill_component");
    }
    let (tpath, tclass) = es.opts.get("_trigger").and_then(|v| v.get("$ref")).and_then(Value::as_str)
        .and_then(|r| r.split_once('#')).ok_or("cast+trigger")?;
    let trig = p.comps.iter().find(|c| c.path == tpath && c.class == tclass).ok_or("cast+trigger")?;
    let mut min_targets = 1;
    let mut trigger_selector = None;
    let mut search_tick_frames = 3u8;
    match tclass {
        "SelectorTrigger" => {
            if trig.opt_i64("_keepTarget") != 0 {
                return Err("cast+trigger_option");
            }
            // SelectorTrigger.Search L78: `count < _minTargetNum`
            // (+0x24) as authored -- the row is not clamped to 1.
            min_targets = trig.opt_i64("_minTargetNum");
            // SelectorTrigger.ctor: CompoundPeriodicTicker(3,
            // waitFirstPeriod=false); Reset swaps in
            // `_overrideSearchTargetTick` (+0x28) when it is >= 0.
            let ov = trig.opts.get("_overrideSearchTargetTick").and_then(|v| v.as_i64()).unwrap_or(-1);
            if ov >= 0 {
                search_tick_frames = u8::try_from(ov).map_err(|_| "cast+trigger_tick")?;
            }
            let sel = p.comps.iter().find(|c| c.path == tpath && SELECTOR_CLASSES.contains(&c.class.as_str()))
                .ok_or("cast+trigger_selector")?;
            let bbf = |k: &str| board.iter().find(|x| x.0.eq_ignore_ascii_case(k)).map(|x| x.1);
            let mut holder = crate::prefab::Comp::default();
            holder.opts.insert("_selector".into(), selector_ref(&sel.path, &sel.class));
            let spec = crate::selector_runtime::compile_selector(&p, &holder, &bbf).map_err(|_| "cast+trigger_selector")?;
            if matches!(spec.range, crate::component::CRange::OwnerRange) {
                return Err("cast+trigger_range");
            }
            trigger_selector = Some(std::sync::Arc::new(spec));
        }
        "AlwaysTrigger" => {
            min_targets = 0;
        }
        _ => return Err("cast+trigger_class"),
    }
    for (k, v) in &ability.opts {
        let anim_action = ability.class == "AnimatedActionToTargetAbility";
        let ok = CAST_ABILITY_OPTIONS.contains(&k.as_str())
            || (anim_action && k == "_actions")
            || (!anim_action && CAST_ATTACK_EXTRA_OPTIONS.contains(&k.as_str()));
        let _ = v;
        if !ok {
            return Err("cast+ability_option");
        }
    }
    if ability.class == "AnimatedActionToTargetAbility"
        && ability.opts.get("_actions").is_some_and(|v| v.get("SerializedState").and_then(Value::as_str).is_some_and(|s| s != "[]"))
    {
        return Err("cast+actions");
    }
    // `_useCachedAtkOnly` is no longer a refusal: `NewDamageNode `
    // L45-49 selects the cached node and the field stays on the variant.

    if ability.opt_i64("_transferSource") != 0
        || ability.opts.get("_extraProjectileKeys").is_some_and(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    {
        return Err("cast+ability_option");
    }
    // Dynamic attackType remains unsupported in this EnemySkill packet
    // path. The class-wide guard in classify restores refusal (
    // L52-56); only the owning damage line may supply its eventual interface.
    let pre_delay = ability.opt_f64("_preDelay");
    if pre_delay < 0.0 || !pre_delay.is_finite() {
        return Err("cast+pre_delay");
    }
    let source = match ability.opt_i64("_selectTargetSource") {
        0 => 1,
        1 | 2 => ability.opt_i64("_selectTargetSource"),
        _ => return Err("cast+target_source"),
    };
    if !matches!(ability.opt_i64("_selectTargetTiming"), 0 | 1) {
        return Err("cast+target_timing");
    }
    let bbf = |k: &str| board.iter().find(|x| x.0.eq_ignore_ascii_case(k)).map(|x| x.1);
    let _projectile_strings=crate::component::AbilityBbStr::set(crate::enemy_casting_buff::board_strings(t,&ability.path));
    let ability_selector = match ability.opts.get("_selector") {
        Some(v) if !v.is_null() => {
            let spec = crate::selector_runtime::compile_selector(&p, ability, &bbf).map_err(|_| "cast+selector")?;
            if matches!(spec.range, crate::component::CRange::OwnerRange) {
                return Err("cast+range");
            }
            Some(std::sync::Arc::new(spec))
        }
        // Source 2 casts on the trigger's target, source 1 on the owner.
        _ => None,
    };
    let dtype = match ability.opt_i64("_damageType") {
        0 => None,
        1 => Some(crate::data::DamageType::Physical),
        2 => Some(crate::data::DamageType::Magical),
        3 => Some(crate::data::DamageType::True),
        _ => return Err("cast+damage_type"),
    };
    let damage = match dtype {
        Some(dt) => {
            if ability.opt_str("_atkScaleKey") != "atk_scale" {
                return Err("cast+atk_scale");
            }
            let scale = Fp::from_data(bbf("atk_scale").unwrap_or_else(|| ability.opt_f64("_atkScale")));
            if scale <= Fp::ZERO {
                return Err("cast+atk_scale");
            }
            Some((dt, scale))
        }
        None => None,
    };
    let projectile = ability.opts.get("_projectileKey").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    if projectile.is_some() && damage.is_none() {
        return Err("cast+projectile_damage");
    }
    // `_selectTargetSource` 2 casts on the trigger's target; without a
    // trigger selector there is none.
    if source == 2 && ability_selector.is_none() && trigger_selector.is_none() {
        return Err("cast+no_target");
    }
    let mut buffs = Vec::new();
    for b in ability.buffs.get("_activeBuffs").into_iter().flatten() {
        match crate::component::bind_buff(b, &bbf, true, true) {
            Ok(Some(cb)) => buffs.push(cb),
            Ok(None) => {}
            Err(_) => return Err("cast+buff"),
        }
    }
    // Historical T11b binding, reachable only with AFTER_AFFECTING_HOST

    //  L37-40 sets pending; L44-80 adds only in a later
    // behaviour Tick observing !isAffecting, never in a packet finish tail.
    let mut after = Vec::new();
    for b in obj.iter().filter(|c| c.class == "BuffAfterAffecting" && c.path == es.path) {
        if b.buffs.keys().any(|k| k != "_buffs") { return Err("cast+after_lists"); }
        for raw in b.buffs.get("_buffs").into_iter().flatten() {
            match crate::component::bind_buff(raw, &bbf, true, true) {
                Ok(Some(cb)) => after.push(cb),
                Ok(None) => {}
                Err(_) => return Err("cast+after_buff"),
            }
        }
    }
    if !after.is_empty() {
        crate::component::validate_switch_modes(&t.prefab, &after).map_err(|_| "cast+after_switch_mode")?;
    }
    if buffs.is_empty() && after.is_empty() && damage.is_none() {
        return Err("cast+no_effect");
    }
    let restored = true;
    Ok(EnemySkillImpl::CooldownCast {
        prefab_key: key,
        cooldown: Fp::from_data(cooldown),
        // EnemySkill.Init L61-74: m_triggerCnt = 0, then
        // PeriodicTimer.Reset(timer, _overwriteInitCooldown >= 0 ? that:
        // data.initCooldown, waitFirstPeriod=true) -- never a fixed 0.
        init_cooldown: { init_cooldown_of(es, row_init_cooldown) },
        max_trigger: max_trigger_of(es),
        ignore_silence: es.opt_i64("_ignoreSilence") != 0,
        anim: ability.opt_str("_animKey").to_string(),
        trigger_selector,
        min_targets: { min_targets },

        // frame, i.e. a one-frame period.
        search_tick_frames: { search_tick_frames },
        ability_selector,
        buffs,
        damage,
        projectile_extra:projectile.as_ref().map(|key|crate::projectile_stop_buffs::compile(key,&bbf,false)).transpose().map_err(|_|"cast+projectile_extra")?.flatten(),
        projectile,
        // `RangedAttack.NewDamageNode ` L45-49 / +0x242.
        cached_atk_only: ability.opt_i64("_useCachedAtkOnly") != 0,
        pre_delay: Fp::from_data(pre_delay),
        after,
    })
}

/// T11a: `EnemySkill.Init ` L61-74 -- the cooldown timer's first
/// period. `_overwriteInitCooldown` (+0x34, int, -1 when the prefab object
/// does not set it) wins when it is >= 0; otherwise the skill row's
/// `initCooldown` (EnemySkillData +0x20) is used. Shared by every skill
/// family: the rule lives in `Init`, not in a per-ability override.
fn init_cooldown_of(es: &crate::prefab::Comp, row_init_cooldown: f64) -> Fp {
    match es.opts.get("_overwriteInitCooldown").and_then(|v| v.as_i64()) {
        //  L67: native int -> float -> FP, not FP(int).
        Some(ov) if ov >= 0 => Fp::from_f32(ov as f32),
        Some(ov) if ov >= 0 => Fp::from_int(ov),
        _ => Fp::from_data(row_init_cooldown),
    }
}

/// T11b: `AbilityRandomGroup` as the EnemySkill's child ability. The group's
/// own options are read with `get_category` (the serialized
/// `_category`) and `OnCastEnd`'s `_clearInternalCooldownWhenFinish`; every
/// `_abilities` member must be an `AnimatedActionToTargetAbility` this host can
/// cast (`_selectTargetSource` 1, its own selector, `_activeBuffs`).
fn classify_random_group(
    p: &crate::prefab::EnemyPrefab,
    key: String,
    board: Vec<(String, f64)>,
    group: &crate::prefab::Comp,
    obj: &[&crate::prefab::Comp],
    child_count: usize,
    s: &Value,
) -> Result<EnemySkillImpl, &'static str> {
    let es = obj.iter().find(|c| c.class == "EnemySkill").ok_or("random_group+no_enemy_skill")?;
    for (k, v) in &es.opts {
        let on = v.as_f64().map(|x| x != 0.0).unwrap_or(!v.is_null());
        if on && !matches!(k.as_str(), "_familyMask" | "_trigger" | "_maxTriggerTime" | "_ignoreSilence"
            | "_immuneStunWhenAffecting" | "_resetCdWaitFirstPeriod" | "_overwriteInitCooldown" | "_addEnemyIdToSignalId") {
            return Err("random_group+enemy_skill_option");
        }
    }
    // AbilityRandomGroup's own serialized fields (+0x120 `_clearInternalCooldownWhenFinish`,
    // +0x124 `_selectMode`, +0x13c `_updateCooldownFromSubAbility`, +0x13d
    // `_selectAbilityForRandomWithConfigurableProb`, +0x148/+0x149 the other
    // two select modes).
    for k in group.opts.keys() {
        if !matches!(k.as_str(), "_abilities" | "_attachPassiveBuffsOnDummy" | "_category" | "_clearInternalCooldownWhenFinish") {
            return Err("random_group+option");
        }
    }
    let _ = group.opt_i64("_attachPassiveBuffsOnDummy");
    let _ = group.opt_i64("_clearInternalCooldownWhenFinish");
    // `_category` 4 is what Ability.get_category reports; M1's enemy-skill host
    // never queries an ability's category 假设：.
    let _ = group.opt_i64("_category");
    let raw = group.opts.get("_abilities").and_then(Value::as_array).ok_or("random_group+abilities")?;
    if raw.is_empty() { return Err("random_group+no_children"); }
    let bbf = |k: &str| board.iter().find(|x| x.0.eq_ignore_ascii_case(k)).map(|x| x.1);
    let mut children = Vec::new();
    let mut children_paths: Vec<String> = Vec::new();
    for r in raw {
        let (path, class) = r.get("$ref").and_then(Value::as_str).and_then(|s| s.split_once('#')).ok_or("random_group+child_ref")?;
        if class != "AnimatedActionToTargetAbility" { return Err("random_group+child_class"); }
        let child = p.comps.iter().find(|c| c.path == path && c.class == class).ok_or("random_group+child_missing")?;
        children_paths.push(path.to_string());
        for k in child.opts.keys() {
            if !CAST_ABILITY_OPTIONS.contains(&k.as_str()) { return Err("random_group+child_option"); }
        }
        if child.opts.get("_actions").is_some() { return Err("random_group+child_actions"); }
        if child.opt_i64("_selectTargetSource") != 1 { return Err("random_group+child_source"); }
        let selector = match child.opts.get("_selector") {
            Some(v) if !v.is_null() => {
                let spec = crate::selector_runtime::compile_selector(p, child, &bbf).map_err(|_| "random_group+child_selector")?;
                Some(std::sync::Arc::new(spec))
            }
            _ => return Err("random_group+child_no_selector"),
        };
        let mut buffs = Vec::new();
        for raw_b in child.buffs.get("_activeBuffs").into_iter().flatten() {
            // The row's blackboard keys are prefixed with the buff key
            // (`syshop_s[atk].duration`), the BuffData's own values first.
            let pref = format!("{}.", raw_b.key.to_ascii_lowercase());
            let child_bb = |k: &str| {
                let want = format!("{pref}{}", k.to_ascii_lowercase());
                board.iter().find(|x| x.0.eq_ignore_ascii_case(&want)).map(|x| x.1).or_else(|| bbf(k))
            };
            match crate::component::bind_buff(raw_b, &child_bb, true, true) {
                Ok(Some(c)) => buffs.push(c),
                Ok(None) => {}
                Err(_) => return Err("random_group+child_buff"),
            }
        }
        if buffs.is_empty() { return Err("random_group+child_no_buff"); }
        let pre = child.opt_f64("_preDelay");
        if !pre.is_finite() || pre < 0.0 { return Err("random_group+child_pre_delay"); }
        children.push(RandomCastChild { ability_selector: selector, buffs, pre_delay: Fp::from_data(pre) });
    }
    // Every ability object of this skill must be the group or one of its
    // `_abilities` members: an unowned ability would be dropped.
    if children.len() != child_count { return Err("random_group+unowned_ability"); }
    let (tpath, tclass) = es.opts.get("_trigger").and_then(|v| v.get("$ref")).and_then(Value::as_str)
        .and_then(|r| r.split_once('#')).ok_or("random_group+trigger")?;
    let trig = p.comps.iter().find(|c| c.path == tpath && c.class == tclass).ok_or("random_group+trigger")?;
    let mut min_targets = 1;
    let mut trigger_selector = None;
    let mut search_tick_frames = 3u8;
    match tclass {
        "SelectorTrigger" => {
            if trig.opt_i64("_keepTarget") != 0 { return Err("random_group+trigger_option"); }
            min_targets = trig.opt_i64("_minTargetNum").max(1);
            let sel = p.comps.iter().find(|c| c.path == tpath && SELECTOR_CLASSES.contains(&c.class.as_str()))
                .ok_or("random_group+trigger_selector")?;
            let mut holder = crate::prefab::Comp::default();
            holder.opts.insert("_selector".into(), selector_ref(&sel.path, &sel.class));
            let spec = crate::selector_runtime::compile_selector(p, &holder, &bbf).map_err(|_| "random_group+trigger_selector")?;
            trigger_selector = Some(std::sync::Arc::new(spec));
            let ov = trig.opt_i64("_overrideSearchTargetTick");
            if ov >= 0 { search_tick_frames = u8::try_from(ov).map_err(|_| "random_group+trigger_tick")?; }
        }
        "AlwaysTrigger" => { min_targets = 0; }
        _ => return Err("random_group+trigger_class"),
    }
    let restored = true;
    Ok(EnemySkillImpl::CooldownRandomCast {
        prefab_key: key,
        cooldown: Fp::from_data(s["cooldown"].as_f64().unwrap_or(0.0)),
        init_cooldown: { init_cooldown_of(es, s["initCooldown"].as_f64().unwrap_or(0.0)) },
        max_trigger: max_trigger_of(es),
        ignore_silence: es.opt_i64("_ignoreSilence") != 0,
        search_tick_frames: { search_tick_frames },
        trigger_selector,
        min_targets,
        children,
        sp_cost: Fp::from_data(s["spCost"].as_f64().unwrap_or(0.0)),
    })
}

fn bb(s: &Value) -> Vec<(String, f64)> {    s["blackboard"].as_array().into_iter().flatten().filter_map(|b| Some((b["key"].as_str()?.to_string(), b["value"].as_f64().unwrap_or(0.0)))).collect()
}

/// The buff a charged next-attack EnemySkill applies to its target.
#[derive(Clone, Debug)]
pub enum Charged {
    /// `stun` row from buff_table at the skill blackboard's `stun` seconds
    /// (historical spec path, unchanged for the C4 family).
    Stun(Fp),
    /// A non-stun `_activeBuffs` row bound at load (T09b).
    Buff(crate::component::CBuff),
}

/// Classify one `skills` entry of an enemy. Err = census label.
pub fn classify(t: &EnemyTemplate, s: &Value) -> Result<EnemySkillImpl, &'static str> {
    let p = crate::prefab::get().enemy(&t.prefab).ok_or("no_prefab")?;
    classify_with_prefab(t, s, p)
}

/// Shared classifier; T12b supplies the original object's explicit Init input.
pub(crate) fn classify_with_prefab(t: &EnemyTemplate, s: &Value, p: &crate::prefab::EnemyPrefab) -> Result<EnemySkillImpl, &'static str> {
    let key = s["prefabKey"].as_str().unwrap_or("").to_string();
    let Some(abs) = p.skill(&key) else {
        // Enemy._AssignSkill: a skills row whose prefabKey has
        // no EnemySkill object gets no instance (disabled in native).
        {
            return Ok(EnemySkillImpl::Disabled { prefab_key: key });
        }

    };
    // Audit before TriggeredCast/AnimOnly as well as CooldownSelfBuff:
    // dormant actions do not make a same-object behaviour inert.
    //  L37-40 / L44-80 / L43-66.
    {}
    let trig: Vec<&str> = p.skill_triggers.get(&key.to_ascii_lowercase()).map(|v| v.iter().map(String::as_str).filter(|c| *c != "EnemySkill").collect()).unwrap_or_default();
    let board = bb(s);
    let sp_cost = s["spCost"].as_f64().unwrap_or(0.0);
    // C22: a skill the component plan compiled as a SkillCast.
    if t.comp.abilities.iter().any(|a| matches!(&a.kind, crate::component::CKind::SkillCast { alias, .. } if alias.eq_ignore_ascii_case(&key))) {
        return Ok(EnemySkillImpl::TriggeredCast { prefab_key: key });
    }
    // C5: the class reading is component.rs's (EmptyAnimatedAbility without
    // buffs / actions is dormant; AlwaysTrigger fires) -- one representation.
    if abs.len() == 1 && crate::component::dormant_ability(&abs[0].class, !abs[0].buffs.is_empty(), !abs[0].actions.is_empty()) && trig.iter().all(|c| *c == "AlwaysTrigger") && board.is_empty() {
        return Ok(EnemySkillImpl::AnimOnly { prefab_key: key, anim: abs[0].anim_key.clone() });
    }
    // C8 cooldown_self_buff (component.rs CLASSES EnemySkill /
    // BuffAfterAffecting): the object is exactly EnemySkill + a dormant
    // EmptyAnimatedAbility + BuffAfterAffecting (+ AlwaysTrigger).
    let obj: Vec<&crate::prefab::Comp> = p.comps.iter().filter(|c| c.path.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case(&key)) && c.path.split('/').any(|s| s == "Skills" || s == "Skill")).collect();
    let classes: Vec<&str> = obj.iter().map(|c| c.class.as_str()).collect();
    // T07a: EnemySkill + ActiveBuffAbility, triggered by a SelfSelector /
    // SelectorTrigger (self is always in range) on the skills cooldown.
    if abs.len() == 1 && abs[0].class == "ActiveBuffAbility" {
        let root = obj.iter().find(|c| c.class == "EnemySkill").ok_or("active_buff+no_enemy_skill")?;
        let prefix = format!("{}/", root.path);
        let sub: Vec<&crate::prefab::Comp> = p.comps.iter().filter(|c| c.path == root.path || c.path.starts_with(&prefix)).collect();
        let sub_classes: Vec<&str> = sub.iter().map(|c| c.class.as_str()).collect();
        for c in &sub_classes {
            if !matches!(*c, "EnemySkill" | "ActiveBuffAbility" | "SelfSelector" | "SelectorTrigger") {
                return Err("active_buff+classes");
            }
        }
        if !sub_classes.contains(&"SelfSelector") || !sub_classes.contains(&"SelectorTrigger") {
            return Err("active_buff+trigger");
        }
        let es = root;
        for (k, v) in &es.opts {
            let on = v.as_f64().map(|x| x != 0.0).unwrap_or(!v.is_null());
            if on && !matches!(k.as_str(), "_familyMask" | "_trigger" | "_maxTriggerTime" | "_ignoreSilence" | "_immuneStunWhenAffecting" | "_resetCdWaitFirstPeriod" | "_overwriteInitCooldown" | "_addEnemyIdToSignalId") {
                return Err("active_buff+enemy_skill_option");
            }
        }
        let ab = sub.iter().find(|c| c.class == "ActiveBuffAbility").ok_or("active_buff+no_ability")?;
        for (k, v) in &ab.opts {
            let on = v.as_f64().map(|x| x != 0.0).unwrap_or(!v.is_null());
            if on && !matches!(k.as_str(), "_familyMask" | "_trigger" | "_maxTriggerTime" | "_ignoreSilence" | "_resetCdWaitFirstPeriod") {
                return Err("active_buff+ability_option");
            }
        }
        if ab.opt_i64("_waitForCasting") != 0 || ab.opt_f64("_preDelay") != 0.0 || ab.opt_f64("_escapeTime") != 0.0 {
            return Err("active_buff+animated");
        }
        let cooldown = s["cooldown"].as_f64().unwrap_or(0.0);
        if sp_cost != 0.0 || cooldown <= 0.0 {
            return Err("active_buff+sp_or_no_cooldown");
        }
        let bbf = |k: &str| board.iter().find(|x| x.0.eq_ignore_ascii_case(k)).map(|x| x.1);
        let mut buffs = Vec::new();
        for b in &abs[0].buffs {
            match crate::component::bind_buff(b, &bbf, true, true) {
                Ok(Some(cb)) => buffs.push(cb),
                Ok(None) => {}
                Err(_) => return Err("active_buff+buff"),
            }
        }
        if buffs.is_empty() {
            return Err("active_buff+no_buff");
        }

        // 假设：. Native lifetime production is a separate step
        // from the still-pending complete cast/timer/StopAffect lifecycle.
        let life = {
            // DoSetData L48-50 -> SetLifeTime L47-104.
            // Preserve the original BuffData array, including entries that
            // bind_buff omits and inline loadFromDB duration placeholders.
            let input = crate::active_buff_lifetime::find("enemies", &t.prefab, &ab.path)
                .map_err(|_| "active_buff+native_lifetime_identity")?;
            // Ability.UpdateBlackboard L46-67: a nonempty metadata
            // prefix needs its own board producer; a raw ESkillData board
            // cannot substitute for it.
            if input.other_fields["_metadata"]["blackboardPrefix"].as_str() != Some("") {
                return Err("active_buff+native_lifetime_blackboard_prefix_host");
            }
            Some(crate::active_buff_lifetime::set_lifetime(input, s.get("blackboard"))
                .map_err(|_| "active_buff+native_lifetime_input_or_host")?)
        };
        let native_spell = {
            let input = crate::active_buff_lifetime::find("enemies", &t.prefab, &ab.path)
                .map_err(|_| "active_buff+native_spell_identity")?;
            // OnEvent4(runAction=false) still dispatches behaviours. This
            // contract proves the original same-object list has none.
            if !crate::active_buff::has_plain_event_list(input) {
                return Err("active_buff+native_spell_behaviour_host");
            }
            let raw = input.buffs.as_array().ok_or("active_buff+native_spell_buff_array")?;
            let mut exact = Vec::new();
            let mut slots = Vec::new();
            for data in raw {
                match crate::component::bind_buff(&crate::prefab::buff_of(data), &bbf, true, true) {
                    Ok(Some(cb)) => { slots.push(Some(exact.len())); exact.push(cb); }
                    Ok(None) => slots.push(None),
                    Err(_) => return Err("active_buff+native_spell_buff"),
                }
            }
            buffs = exact;
            Some(crate::active_buff::Plan { input,
                board: s.get("blackboard").cloned().ok_or("active_buff+native_spell_blackboard")?,
                buff_slots: slots })
        };
        return Ok(EnemySkillImpl::ActiveBuffCooldown {
            prefab_key: key,
            cooldown: Fp::from_data(cooldown),
            // EnemySkill.Init L61-74 (shared with every family).
            init_cooldown: init_cooldown_of(es, s["initCooldown"].as_f64().unwrap_or(0.0)),
            max_trigger: max_trigger_of(es),
            ignore_silence: es.opt_i64("_ignoreSilence") != 0,
            buffs,
            life,
            native_spell,
        });
    }
    if abs.len() == 1 && classes.contains(&"BuffAfterAffecting") && abs[0].class == "EmptyAnimatedAbility" {
        if !crate::component::dormant_ability(&abs[0].class, !abs[0].buffs.is_empty(), !abs[0].actions.is_empty()) || abs[0].class != "EmptyAnimatedAbility" {
            return Err("buff_after_affecting+ability");
        }
        if classes.iter().any(|c| !matches!(*c, "EnemySkill" | "EmptyAnimatedAbility" | "BuffAfterAffecting" | "AlwaysTrigger")) || !classes.contains(&"AlwaysTrigger") {
            return Err("buff_after_affecting+trigger");
        }
        let es = obj.iter().find(|c| c.class == "EnemySkill").ok_or("buff_after_affecting+no_enemy_skill")?;
        // `_immuneStunWhenAffecting`: EnemySkill.get_abnormalImmuneMask
        //  = flag & 1 (stun) while the skill is affecting; the
        // cast here is instantaneous (C4: the animation holds nothing), so
        // the window is empty 假设：.
        for (k, v) in &es.opts {
            let on = v.as_f64().map(|x| x != 0.0).unwrap_or(!v.is_null());
            if on && !matches!(k.as_str(), "_familyMask" | "_trigger" | "_maxTriggerTime" | "_ignoreSilence" | "_immuneStunWhenAffecting" | "_resetCdWaitFirstPeriod" | "_overwriteInitCooldown" | "_addEnemyIdToSignalId") {
                return Err("buff_after_affecting+enemy_skill_option");
            }
        }
        // `_overwriteInitCooldown`: EnemySkill.Init L61-74 reads it
        // as the cooldown timer's first period (`init_cooldown_of`), so it is
        // not a refusal.
        let bac = obj.iter().find(|c| c.class == "BuffAfterAffecting").unwrap();
        if bac.buffs.keys().any(|k| k != "_buffs") {
            return Err("buff_after_affecting+lists");
        }
        let cooldown = s["cooldown"].as_f64().unwrap_or(0.0);
        if sp_cost != 0.0 || cooldown <= 0.0 {
            return Err("buff_after_affecting+sp_or_no_cooldown");
        }
        let bbf = |k: &str| board.iter().find(|x| x.0.eq_ignore_ascii_case(k)).map(|x| x.1);
        let mut buffs = Vec::new();
        for b in bac.buffs.get("_buffs").into_iter().flatten() {
            match crate::component::bind_buff(b, &bbf, true, true) {
                // C9: the SwitchMode node compiles now, but a skill-driven
                // switch would need the target mode's objects compiled and
                // checked (component.rs pass 1 reads ability buffs only):
                // still refused whole, under the C8 label.
                Ok(Some(cb)) if cb.graph.as_ref().is_some_and(|g| {
                    let mut m = Vec::new();
                    g.switch_modes(&mut m);
                    !m.is_empty()
                }) => return Err("buff_after_affecting+buff"),
                Ok(Some(cb)) => buffs.push(cb),
                Ok(None) => {}
                Err(_) => return Err("buff_after_affecting+buff"),
            }
        }
        if buffs.is_empty() {
            return Err("buff_after_affecting+no_buff");
        }
        return Ok(EnemySkillImpl::CooldownSelfBuff {
            prefab_key: key,
            cooldown: Fp::from_data(cooldown),
            // EnemySkill.Init L61-74 (shared with every family).
            init_cooldown: init_cooldown_of(es, s["initCooldown"].as_f64().unwrap_or(0.0)),
            max_trigger: max_trigger_of(es),
            ignore_silence: es.opt_i64("_ignoreSilence") != 0,
            buffs,
            anim: abs[0].anim_key.clone(),
        });
    }
    if abs.len() == 1
        && matches!(abs[0].class.as_str(), "MeleeAttack" | "RangedAttack" | "AnimatedActionToTargetAbility")
        && sp_cost == 0.0
    {
        let ab = obj.iter().find(|c| c.class == abs[0].class).ok_or("cast+no_ability")?;
        return classify_cooldown_cast(t, p, key, board, ab, obj.as_slice(), s["cooldown"].as_f64().unwrap_or(0.0), s["initCooldown"].as_f64().unwrap_or(0.0));
    }
    if abs.iter().any(|a| a.class == "AbilityRandomGroup") {
        // One group and only its `AnimatedActionToTargetAbility` members: an
        // unowned ability object of this skill would be dropped. The row is
        // gated by its cooldown or by its SP cost (`CheckAvailable`
        //  L79-88); a row with neither would cast every frame.
        let groups = abs.iter().filter(|a| a.class == "AbilityRandomGroup").count();
        if groups != 1 || abs.iter().any(|a| !matches!(a.class.as_str(), "AbilityRandomGroup" | "AnimatedActionToTargetAbility")) {
            return Err("random_group+unowned_ability");
        }
        let cooldown = s["cooldown"].as_f64().unwrap_or(0.0);
        let sp_cost = s["spCost"].as_f64().unwrap_or(0.0);
        if cooldown <= 0.0 && sp_cost <= 0.0 { return Err("random_group+no_gate"); }
        let g = obj.iter().find(|c| c.class == "AbilityRandomGroup").ok_or("random_group+no_group")?;
        return classify_random_group(p, key, board, g, obj.as_slice(), abs.len() - 1, s);
    }
    if abs.len() == 1 && matches!(abs[0].class.as_str(), "MeleeAttack" | "RangedAttack") {
        let a = &abs[0];
        let single_buff = a.actions.is_empty() && a.buffs.len() == 1 && !a.buffs[0].key.is_empty();
        let stun_only = single_buff && a.buffs[0].key == "stun";
        let keys: Vec<&str> = board.iter().map(|x| x.0.as_str()).collect();
        // The handbook line is the only source that says "after N attacks the
        // next one...". Two phrasings are the same single-target mechanism
        // (T09b): "攻击N次后，下一次攻击会晕眩目标" and "能在数次攻击后晕眩
        // 我方单位"; "晕眩周围所有我方单位" (dfat) is an AoE of a different
        // shape and stays refused.
        let relaxed = true;
        let handbook_stun = {
            t.abilities.iter().any(|x| x.contains("下一次攻击会晕眩目标") || x.contains("次攻击后晕眩我方单位"))
        };
        // A non-stun row needs a target-scoped "apply X to the target" line.
        let handbook_buff = t.abilities.iter().any(|x| x.contains("对目标施加"));
        if stun_only && keys == ["stun"] && sp_cost >= 1.0 {
            if handbook_stun {
                return Ok(EnemySkillImpl::NextAttackStun { prefab_key: key, sp_cost: Fp::from_data(sp_cost), stun: Fp::from_data(board[0].1), anim: a.anim_key.clone() });
            }
            return Err("next_attack_stun+text");
        }
        if single_buff && sp_cost >= 1.0 && handbook_buff && keys.len() == 1 && a.buffs[0].key != "stun" {
            // C11 BuffDbLoad: loadFromDB binds the buff_table row with the
            // skill blackboard merged in (the row's own `durationKey`, e.g.
            // e2c_cold -> freeze, reads the skill's value).
            let bbf = |k: &str| board.iter().find(|x| x.0.eq_ignore_ascii_case(k)).map(|x| x.1);
            match crate::component::bind_buff(&a.buffs[0], &bbf, true, true) {
                Ok(Some(buff)) if buff.life.is_some() => {
                    return Ok(EnemySkillImpl::NextAttackBuff { prefab_key: key, sp_cost: Fp::from_data(sp_cost), buff, anim: a.anim_key.clone() });
                }
                _ => {}
            }
        }
        return Err("attack_other");
    }
    Err(match abs.first().map(|a| a.class.as_str()) {
        Some("EmptyAnimatedAbility") => "animated_other",
        Some(c) if c.contains("Buff") => "buff",
        Some(c) if c.contains("Action") => "action",
        _ => "other",
    })
}
