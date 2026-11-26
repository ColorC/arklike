//! A6 g9g: `Unit._commonAbilities` RangedAttackWithExtraActions of a
//! predefined Trap (first user: trap_042_tidectrl LowTide / HighTide / Ebb).
//!
//! Native chain (spec rule-spec unless noted; rule-spec tokens in brackets):
//! * RangedAttackWithExtraActions.GetProjectileActions f67d80:
//!   new list; `ev == 0 && !_overwriteAbilityActions` -> AddRange(m_actions);
//!   `ev == _actionEvent` -> AddRange(_actions.m_actions) (null wrapper NRE);
//!   then +0x560 slot66 Ability.PreprocessActionsForProjectile(list).
//! * Ability.PreprocessActionsForProjectile 603c00: owner valid
//!   -> for each top-level node, `as IDamageOrHealSourceNode`;
//!   only a successful cast calls PreprocessForProjectile(owner). Every
//!   other node is untouched (no default case, no recursion).
//! * Projectile.ActionController.RegisterActions /
//!   InitFromProjectile 920280: per event 0..6 m_actionsToAttach[ev] =
//!   GetActionNodes(ev) (= the ability's GetProjectileActions(ev)).
//! * AbstractBasicAttack.DoSetData f3f140: base m_actions = [damage node
//!   (atkScale merged with blackboard `_atkScaleKey`),...]. This is the
//!   event-0 (ON_HIT_OBJECT) list; it is not hosted here (see `Event::Base`).
//! * RangedAttack.OnCastOnTarget f6a9b0: `_projectileDestination == 3` ->
//!   FixedPosition(target.locatable) -> CreateProjectile. Projectile.
//!   SetTraceTarget 9194f0 keeps a null trace for a FixedPosition, so
//!   `_DealHitTraceTarget` 91a390 never produces ON_HIT_OBJECT (猜想, see SPEC).
//! * SimpleProjectile.GetLifeTime 9366a0 / Projectile.OnTick 918540:
//!   `_lifeTimeType 0` (IMMEDIATELY) -> lifetime 0 -> StopMe 9198f0 on the
//!   first tick -> SelectorHitBehaviour.OnProjectileStop df18e0
//!   (`_onlyCheckHitWhenStop`) -> TileSelectorHitBehaviour.DoSelectTargetToHit
//!   dfc660: `!_onlyInputPos` -> selector.FindTiles(pos) -> per tile
//!   Projectile.RunActions(ON_HIT_TILE = 2, tile) 9193f0 ->
//!   ActionController.RunActionsOnTile 9213a0 (Context: projectile, source,
//!   tile, mainTarget = trace target, ability; ActionUtil.RunActions).
//! * RangeSelector.FindTiles a3a360 -> GlobalRange.FindTiles 9fcb20 (row-
//!   major Map[row, col], validator = TileSelector.ValidateTile a4cec0:
//!   owner valid && !_ignoreHitRange -> Entity.IsTargetInHitRange, then
//!   TileSelector.Options.Verify a49200) -> TileSelector.OnPostFilter a4bba0.
//!
//! Admission is per class and serialized fields: every field outside the
//! read profile is an explicit refusal (never a default). No unit id test.
use serde_json::Value;
use std::sync::{Arc, OnceLock};

pub(crate) const CLASS: &str = crate::extra_projectile_inputs::CLASS;
/// Projectile.Event (rule-symbols fields.jsonl): ON_HIT_OBJECT 0,
/// ON_REACHED_TARGET 1, ON_HIT_TILE 2, ON_PROJECTILE_STOP 3, ELIMINATE 4,
/// BORN 5, TRIGGER 6. InitFromProjectile 920280 loops `ev < 7`.
pub(crate) const EVENT_COUNT: i32 = 7;
pub(crate) const ON_HIT_TILE: usize = 2;

/// IDamageOrHealSourceNode implementers carrying PreprocessForProjectile
/// (rule-symbols methods.jsonl, `PreprocessForProjectile` slot 8). Such a
/// node inside the extra list would need its owner snapshot Host.
const DAMAGE_OR_HEAL_SOURCE_NODES: &[&str] = &[
    "AutoChessDamageSplit", "ApplyDamage", "AdvancedApplyDamage", "NoSourceDamage", "NoSourceDamageNew",
    "NoSourceGlobalDamageScaleByBuffCnt", "FixedValueDamage", "DamageViaMaxHpRatio", "DamageViaCurHpRatio",
    "DamageByDistance", "DamageViaAttr", "DamageViaEs", "InverseDamage", "DamageSplit", "DamageSplitToBuffKeySources",
    "AOEDamage", "AOEDamageFromProjectile", "BleedingDamagePerSec", "SplitDamageToNearbyOperators", "ApplyElementDamage",
    "AOEElementDamage", "ApplyElementDamageBasedOnDamageValue", "ApplyFixedElementDamage", "FetchEnemyHpToHost",
    "FetchHpToBlackboard", "SplitDamageByMultiAttack", "ApplyHeal", "FixedValueHeal", "AdvancedApplyHeal", "HealViaDamage",
    "AdvancedHealViaDamage", "HealViaMaxHpRatio", "HealCurrentGiantBossViaMaxHpRatio", "HealToken", "ApplyElementHeal",
    "ElementHealViaMaxHpRatio", "FixedValueElementHeal", "HealSplitToUnionFindMembers", "LegionModeOnlyGlobalDamageFromCard",
];

/// Every serialized field of the read profile with its only admitted value.
/// `_actionEvent/_overwriteAbilityActions/_actions` (extra_projectile_inputs),
/// `_projectileKey`, `_selector`, `_metadata`, `_cooldown(Key)` and the base
/// damage inputs are read separately below.
const PROFILE: &[(&str, &str)] = &[
    ("_activeBuffs", "[]"), ("_affectedBySlowDown", "0"), ("_allowNoTarget", "0"), ("_alwaysIncludeTarget", "0"),
    ("_animKey", "\"\""), ("_attachPassiveBuffsOnDummy", "1"), ("_checkFaceToFirstCastTargetDownAttack", "0"),
    ("_deliveryParaWhenReplaceActionNode", "0"), ("_downAnimKey", "\"\""), ("_downEndAnimKey", "\"\""),
    ("_elementDamageType", "0"), ("_emitToInputPosWhenTargetIsInvalid", "0"), ("_emitToInputRootTileWhenTargetIsInvalid", "0"),
    ("_endAnimKey", "\"\""), ("_escapeTime", "0.0"), ("_extraProjectileKeys", "[]"), ("_faceToDefault", "0"),
    ("_faceToFirstCastTarget", "0"), ("_faceToFront", "0"), ("_fireAttackFinishWhenProjectileInvalid", "0"),
    ("_fireCreateProjectileEvent", "0"), ("_forceAsDmgOrHealAbility", "0"), ("_forceFaceToDirection", "0"),
    ("_ignoreIfOwnerDead", "0"), ("_ignorePalsyInterrupt", "0"), ("_interruptAbilityOnDetach", "0"), ("_interuptIfTargetDead", "0"),
    ("_maxAnimScale", "-1.0"), ("_minPostDelayWhenProjectileInvalid", "0.0"), ("_mountGroup", "{\"loopType\":0,\"mountPoints\":[]}"),
    ("_notClearProjectileWhenCastEnd", "0"), ("_onlyPlayEndAnimWhenIsLastAbility", "0"), ("_preDelay", "0.0"),
    ("_projectileDestination", "3"), ("_resetCdStrategy", "1"), ("_selectTargetSource", "1"), ("_selectTargetTiming", "0"),
    ("_timeMode", "2"), ("_transferSource", "0"), ("_upAnimKey", "\"\""), ("_upEndAnimKey", "\"\""), ("_useCachedAtkOnly", "0"),
    ("_useDynamicAttackType", "0"), ("_useMountGroup", "0"), ("_waitForAnimEndWhenProjectileInvalid", "0"),
    ("_waitForAttackEvent", "0"), ("_waitForProjectileInvalid", "0"), ("m_Enabled", "1"),
];
/// Read separately (see module doc): never compared to PROFILE.
const READ_FIELDS: &[&str] = &[
    "_actionEvent", "_overwriteAbilityActions", "_actions", "_projectileKey", "_selector", "_metadata",
    "_cooldown", "_cooldownKey",
    // AbstractBasicAttack.DoSetData f3f140: inputs of the base (event 0)
    // damage node only; that list is `Event::Base` and never executed here.
    "_atkScale", "_atkScaleKey", "_damageType", "_attackType", "_epDamageRatio", "_extraDamageType",
    // Presentation: the facing of a `_isFixedRotation` Trap (猜想, SPEC) and
    // the visual muzzle used only by non-FixedPosition destinations.
    "_faceToTarget", "_mountPointType",
];

/// TileSelector.Options.Verify a49200, the fields this profile admits.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TileFilter {
    pub buildable_type: i64,
    pub allow_none_buildable: bool,
    pub passable_mask: i64,
    pub allow_none_passable: bool,
    pub check_buildable_or_passable: bool,
    pub advanced_mask: i64,
    pub advanced_except: bool,
    pub allow_all_advanced: bool,
    pub check_height: bool,
    pub height_type: i64,
}

impl TileFilter {
    /// a49200, literally: (buildable OR/AND passable) && advanced && height;
    /// the other predicates are fixed to their `false`/empty branch by
    /// admission (`checkTileMode/MoveCost/TileTypes/ExtraBuildableCheckers/
    /// TileHidden` false, both blackboard keys empty -> true).
    pub(crate) fn verify(&self, tile: &crate::data::Tile) -> bool {
        let b = self.buildable_type & tile.buildable;
        let build_ok = if self.allow_none_buildable && tile.buildable == 0 { true }
            else { b == self.buildable_type || b > 0 };
        let p = self.passable_mask & tile.passable_mask;
        let pass_ok = if self.allow_none_passable && tile.passable_mask == 0 { true }
            else { p == self.passable_mask || p > 0 };
        let either = if self.check_buildable_or_passable { build_ok || pass_ok } else { build_ok && pass_ok };
        let a = self.advanced_mask & tile.advanced_buildable_mask;
        let adv_ok = if self.allow_all_advanced { true }
            else { self.advanced_except ^ (a == self.advanced_mask || a > 0) };
        let height_ok = !self.check_height || self.height_type == tile.height_type;
        adv_ok && either && height_ok
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ProjectilePlan {
    pub key: String,
    pub filter: TileFilter,
    /// TileSelector.ValidateTile a4cec0: false -> owner hit-range check.
    pub ignore_hit_range: bool,
}

/// One `m_actionsToAttach[ev]` list after GetProjectileActions + Preprocess.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Event {
    Empty,
    /// The event's list contains the base m_actions (event 0, not
    /// overwritten). Its damage node needs the AbstractBasicAttack
    /// DoSetData/CreateDamageNode + PreprocessForProjectile Hosts.
    Base(String),
    Ops(Arc<Vec<crate::nodes::Op>>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plan {
    pub path: String,
    /// Ability.get_searchName 605b90: namedAsAlias, else GameObject name.
    pub search_name: String,
    pub selection: crate::extra_projectile_inputs::Plan,
    /// Index = Projectile.Event (0..7).
    pub events: Vec<Event>,
    pub projectile: ProjectilePlan,
    /// Ability.get_cooldown (timeMode 2 -> `_cooldown` overridden by the
    /// Unit.InitCommonAbilities blackboard `_cooldownKey`, GetFloatOrDefault).
    pub cooldown: f32,
}

fn json(text: &str) -> Value { serde_json::from_str(text).expect("profile literal") }
fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

fn projectiles() -> &'static Value {
    static P: OnceLock<Value> = OnceLock::new();
    P.get_or_init(|| {
        let v: Value = serde_json::from_str(crate::rule_data_str!("predefined_ranged_extra_projectiles.json")).expect("ranged extra projectiles");
        assert_eq!(v["schema"], "ak_game.predefined-ranged-extra-projectiles.v1");
        v
    })
}

fn require(f: &Value, what: &str, key: &str, want: &str) -> Result<(), String> {
    let got = f.get(key).ok_or_else(|| format!("{what} {key} missing"))?;
    if !same(got, &json(want)) { return Err(format!("{what} {key}={got} Host missing")); }
    Ok(())
}

fn exact(f: &Value, what: &str, fields: &[(&str, &str)], read: &[&str]) -> Result<(), String> {
    let obj = f.as_object().ok_or_else(|| format!("{what} fields missing"))?;
    for k in obj.keys() {
        if !fields.iter().any(|(n, _)| *n == k.as_str()) && !read.contains(&k.as_str()) {
            return Err(format!("{what} unknown field {k}"));
        }
    }
    for (k, v) in fields { require(f, what, k, v)?; }
    Ok(())
}

/// Projectile prefab: SimpleProjectile + TileSelectorHitBehaviour +
/// TileSelector + GlobalRange, every field of the read profile.
pub(crate) fn compile_projectile(key: &str) -> Result<ProjectilePlan, String> {
    let e = &projectiles()["entities"][key];
    let comps = e["components"].as_array().ok_or_else(|| format!("RangedExtra projectile {key}: extracted prefab missing"))?;
    let classes: Vec<&str> = comps.iter().filter_map(|c| c["class"].as_str()).collect();
    if classes != ["SimpleProjectile", "TileSelectorHitBehaviour", "TileSelector", "GlobalRange"] {
        return Err(format!("RangedExtra projectile {key}: component set {classes:?} Host missing"));
    }
    let sp = &comps[0]["fields"];
    let what = &format!("RangedExtra projectile {key} SimpleProjectile");
    exact(sp, what, &[
        ("m_Enabled", "1"), ("_randomDelayToBorn", "0.0"), ("_bodyTransform", "null"), ("_keepAlreadyHitTime", "-1.0"),
        ("_mainEffect", "\"\""), ("_clearMainEffectWhenReached", "0"), ("_fixDealHitTargetLeft", "0"),
        ("_stopGraphicProjectileWhenClearMainEffect", "0"), ("_overrideAudioSignal", "\"\""), ("_fireProjectileReachedEvent", "0"),
        ("_eliminatableStatus", "0"), ("_movementAdjustableStatus", "0"), ("_managedBySource", "0"), ("_projectileType", "0"),
        ("_containsChildrenBehaviours", "0"), ("_canHitSameTargetMultipleTimes", "0"),
        // GetLifeTime 9366a0: IMMEDIATELY -> 0; OnTick 918540 stops at once.
        ("_lifeTimeType", "0"), ("_lifeTime", "0.0"), ("_getLifeTimeFromBB", "0"),
        ("_hitNumType", "2"), ("_maxHitNum", "1"), ("_getMaxHitNumFromBB", "0"), ("_maxHitNumBBKey", "\"\""),
        ("_stopAfterMaxHit", "1"), ("_stopAfterFirstHit", "0"), ("_stopWhenSourceInvalid", "0"),
        // Trace target null for FixedPosition: the end-hit has no target.
        ("_alwaysHitTraceTargetInTheEnd", "1"), ("_alwaysHitTraceTargetWhenReached", "0"), ("_alwaysReachInTheEnd", "0"),
        ("_limitedMaxHitNumToSourceBlockedCnt", "0"), ("_allowZeroBlockCntLimit", "0"),
        ("_actionController", "{\"_detachBuffsWhenTargetLeave\":0,\"_detachAllBuffsWhenStopped\":0,\"_onlyAddBuffsToTraceTarget\":0,\"_onlyAddBuffsToTargetOnce\":0,\"_dontAddBuffs\":0,\"_excludeAttachments\":0,\"_useSelfBlackboard\":0,\"_extraBuffsInTheEnd\":[],\"_useExtraBuffsWhenStopHit\":0,\"_addExtraBuffsWhenReached\":0,\"_detachAllExtraBuffsWhenStopped\":0}"),
    ], &[])?;
    let hb = &comps[1]["fields"];
    let what = &format!("RangedExtra projectile {key} TileSelectorHitBehaviour");
    exact(hb, what, &[
        ("m_Enabled", "1"), ("_resetRangeSelectorByBB", "0"), ("_ignoreRangeScale", "1"), ("_interval", "0.0"),
        ("_waitFirstPeriod", "0"), ("_firstPeriod", "-1.0"), ("_onlyCheckHitWhenReachTarget", "0"),
        // OnProjectileStop df18e0 -> DoSelectTargetToHit dfc660.
        ("_onlyCheckHitWhenStop", "1"), ("_exceptTraceTarget", "0"), ("_hitPasserby", "0"), ("_ignoreSmallEps", "0"),
        ("_effectsWhenSelectPredict", "0.0"), ("_selectEffectOnGround", "0"), ("_effectsWhenSelect", "[]"), ("_playAudioWhenSelect", "0"),
        ("_intervalBbKey", "\"interval\""), ("_limitedHitTimesBbKey", "\"\""), ("_limitedHitTimes", "0"),
        ("_stopWhenLimitedHitTimesUsedUp", "0"), ("_exceptSource", "0"), ("_onlyInputPos", "0"),
    ], &["_selector"])?;
    if hb["_selector"]["$ref"].as_str().is_none_or(|r| !r.ends_with("#TileSelector")) {
        return Err(format!("RangedExtra projectile {key}: hit selector reference Host missing"));
    }
    let ts = &comps[2]["fields"];
    let what = &format!("RangedExtra projectile {key} TileSelector");
    exact(ts, what, &[
        ("m_Enabled", "1"),
        // OnPostFilter a4bba0 / Reset a4c0e0 / _DoFilter a4e420 (no case 0).
        ("_filterType", "0"), ("_limitTargetNum", "0"), ("_maxNum", "1"), ("_tileOrTokenIdListPreferred", "[]"),
        ("_tileSortType", "0"), ("_targetSide", "0"), ("_targetMotion", "0"), ("_targetCategory", "0"),
        ("_needProfessionMask", "0"), ("_checkUnitType", "0"), ("_unitTypeMask", "0"), ("_excludeAllCharacter", "0"),
        ("_randomBeforeShrink", "0"), ("_fixedDistance", "0"), ("_blackboardKey", "\"\""), ("_chrBuffKey", "\"\""),
        ("_enemyBuffKey", "\"\""), ("_distValue", "0"), ("_distCompareType", "0"), ("_enemyKeys", "[]"),
        ("_filterBlackboardKey", "\"\""), ("_blackboardKeys", "[]"), ("_excludeCamouflagCharacter", "0"),
        ("_alwaysSort", "0"), ("_alwaysRandomInTheEnd", "1"), ("_ignoreBlackList", "0"), ("_extraFilterTypeList", "[]"),
        ("_excludeOwnerRootTile", "0"), ("_ownerRespawnSelfBuildCheckParams", "{\"ignoreBuildableType\":0}"),
        ("_ownerRespawnSelfIgnoreAdvancedBuildableMask", "1"),
    ], &["_options", "_ignoreHitRange"])?;
    let o = &ts["_options"];
    let what = &format!("RangedExtra projectile {key} TileSelector.Options");
    exact(o, what, &[
        ("checkExtraBuildableCheckers", "0"), ("checkTileMode", "0"), ("modeIndex", "-1"), ("checkTileMoveCost", "0"),
        ("moveCostCompareType", "0"), ("moveCostThreshold", "0"), ("allowedTileBlackboardKey", "\"\""),
        ("excludeTileBlackboardKey", "\"\""), ("checkTileTypes", "0"), ("exceptTileTypes", "0"), ("checkTileHidden", "0"),
    ], &["buildableType", "allowNoneBuildableType", "passableMask", "allowNonePassableMask", "checkBuildableOrPassable",
         "advancedBuildableMask", "advancedBuildableMaskExcept", "allowAllAdvancedBuildableMask", "heightType", "checkHeightType",
         // checkTileTypes=0: the mask is never read by a49200.
         "tileTypesMask"])?;
    let int = |k: &str| o[k].as_i64().ok_or_else(|| format!("{what} {k} not integer"));
    let flag = |k: &str| -> Result<bool, String> { match o[k].as_i64() { Some(0) => Ok(false), Some(1) => Ok(true), _ => Err(format!("{what} {k} not bool")) } };
    let filter = TileFilter {
        buildable_type: int("buildableType")?, allow_none_buildable: flag("allowNoneBuildableType")?,
        passable_mask: int("passableMask")?, allow_none_passable: flag("allowNonePassableMask")?,
        check_buildable_or_passable: flag("checkBuildableOrPassable")?,
        advanced_mask: int("advancedBuildableMask")?, advanced_except: flag("advancedBuildableMaskExcept")?,
        allow_all_advanced: flag("allowAllAdvancedBuildableMask")?,
        check_height: flag("checkHeightType")?, height_type: int("heightType")?,
    };
    let ignore_hit_range = match ts["_ignoreHitRange"].as_i64() { Some(0) => false, Some(1) => true, _ => return Err(format!("{what} _ignoreHitRange not bool")) };
    exact(&comps[3]["fields"], &format!("RangedExtra projectile {key} GlobalRange"), &[("m_Enabled", "1"), ("_useBlackboardRangeId", "0")], &[])?;
    Ok(ProjectilePlan { key: key.to_string(), filter, ignore_hit_range })
}

/// ActionArray.SerializedState -> live node list, then the Preprocess
///  cast test on each top-level node.
fn compile_extra(actions: &Value, bb: &dyn Fn(&str) -> Option<f64>, strings: &dyn Fn(&str) -> Option<String>) -> Result<Vec<crate::nodes::Op>, String> {
    if actions["SerializedObjectReferences"].as_array().is_some_and(|r| !r.is_empty()) {
        return Err("RangedExtra ActionArray object references Host missing".into());
    }
    let list: Value = match &actions["SerializedState"] {
        Value::String(s) => serde_json::from_str(s).map_err(|e| format!("RangedExtra ActionArray state: {e}"))?,
        Value::Null => return Err("RangedExtra ActionArray null SerializedState Host missing".into()),
        _ => return Err("RangedExtra ActionArray state shape".into()),
    };
    let nodes = list.as_array().ok_or("RangedExtra ActionArray state is not a list")?;
    for n in nodes {
        let ty = n["$type"].as_str().ok_or("RangedExtra ActionArray node $type missing")?;
        let class = ty.split(',').next().unwrap_or("").rsplit('+').next().unwrap_or("");
        if DAMAGE_OR_HEAL_SOURCE_NODES.contains(&class) {
            return Err(format!("RangedExtra Preprocess0600f683 {class}.PreprocessForProjectile owner snapshot Host missing"));
        }
    }
    crate::nodes::compile_projectile_actions(&list, bb, strings)
}

pub(crate) fn compile_one(raw_fields: &Value, path: &str, all_names: &[String], bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>) -> Result<Plan, String> {
    exact(raw_fields, &format!("{path}:RangedAttackWithExtraActions"), PROFILE, READ_FIELDS)?;
    let f = raw_fields;
    if f["_selector"]["$ref"].as_str() != Some(format!("{path}#SelfSelector").as_str()) {
        return Err(format!("{path}: RangedAttackWithExtraActions selector Host missing"));
    }
    if f["_metadata"]["blackboardPrefix"].as_str() != Some("") {
        return Err(format!("{path}: metadata blackboard prefix Host missing"));
    }
    let alias = f["_metadata"]["namedAsAlias"].as_str().ok_or_else(|| format!("{path}: metadata alias missing"))?;
    let search_name = if alias.is_empty() { path.rsplit('/').next().unwrap_or(path).to_string() } else { alias.to_string() };
    // Entity.TryFindFirstAttachedAbility 72fda0 returns the FIRST match in
    // m_abilities; an equal name elsewhere needs that container order Host.
    if all_names.iter().filter(|n| **n == search_name).count() != 1 {
        return Err(format!("{path}: ability name {search_name} shared; TryFindFirstAttachedAbility order Host missing"));
    }
    let selection = crate::extra_projectile_inputs::load(path)?;
    let mut events = Vec::with_capacity(EVENT_COUNT as usize);
    for ev in 0..EVENT_COUNT {
        let sel = selection.input.select_event(ev)?;
        if sel.include_base_actions {
            events.push(Event::Base(format!("{path}: RangedAttack base m_actions (event {ev}) DoSetData f3f140 damage node Host missing")));
            continue;
        }
        events.push(match sel.extra_array {
            None => Event::Empty,
            Some(arr) => Event::Ops(Arc::new(compile_extra(&arr, bb, strings).map_err(|e| format!("{path}: {e}"))?)),
        });
    }
    let key = f["_projectileKey"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| format!("{path}: projectile key missing"))?;
    let projectile = compile_projectile(key).map_err(|e| format!("{path}: {e}"))?;
    let ck = f["_cooldownKey"].as_str().ok_or_else(|| format!("{path}: cooldown key missing"))?;
    let base = f["_cooldown"].as_f64().ok_or_else(|| format!("{path}: cooldown missing"))? as f32;
    let cooldown = if ck.is_empty() { base } else { bb(ck).map(|v| v as f32).unwrap_or(base) };
    if !cooldown.is_finite() || cooldown < 0.0 { return Err(format!("{path}: cooldown {cooldown} Host missing")); }
    Ok(Plan { path: path.to_string(), search_name, selection, events, projectile, cooldown })
}

/// Compile every `_commonAbilities` RangedAttackWithExtraActions of the
/// predefined Unit in `raw` (the extracted prefab entity). Returns the
/// plans and the GameObject paths they own (to be removed from the common
/// component compiler, whose refusal they replace). Any error leaves the
/// caller's original refusal in place.
pub(crate) fn compile(raw: &Value, bb: &dyn Fn(&str) -> Option<f64>, strings: &dyn Fn(&str) -> Option<String>) -> Result<Vec<Plan>, String> {
    let comps = raw["components"].as_array().ok_or("predefined prefab components missing")?;
    let Some(unit) = comps.iter().find(|c| c["kind"] == "unit") else { return Ok(vec![]); };
    if !matches!(unit["class"].as_str(), Some("Trap")) { return Ok(vec![]); }
    let refs: Vec<String> = unit["fields"]["_commonAbilities"].as_array().into_iter().flatten()
        .filter_map(|r| r["$ref"].as_str()).filter(|r| r.ends_with(&format!("#{CLASS}")))
        .map(|r| r.split('#').next().unwrap().to_string()).collect();
    if refs.is_empty() { return Ok(vec![]); }
    // Ability names visible to TryFindFirstAttachedAbility on this unit.
    let names: Vec<String> = comps.iter().filter(|c| c["kind"] == "ability").filter_map(|c| {
        let path = c["go_path"].as_str()?;
        let alias = c["fields"]["_metadata"]["namedAsAlias"].as_str().unwrap_or("");
        Some(if alias.is_empty() { path.rsplit('/').next().unwrap_or(path).to_string() } else { alias.to_string() })
    }).collect();
    let mut plans = Vec::new();
    for path in refs {
        let here: Vec<&Value> = comps.iter().filter(|c| c["go_path"] == path.as_str()).collect();
        let classes: Vec<&str> = here.iter().filter_map(|c| c["class"].as_str()).collect();
        if classes != [CLASS, "SelfSelector"] {
            return Err(format!("{path}: RangedAttackWithExtraActions GameObject components {classes:?} Host missing"));
        }
        exact(&here[1]["fields"], &format!("{path}:SelfSelector"), &[("m_Enabled", "1")], &[])?;
        plans.push(compile_one(&here[0]["fields"], &path, &names, bb, strings)?);
    }
    Ok(plans)
}
