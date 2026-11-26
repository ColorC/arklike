//! Review round 3: the hit behaviours of a normal attack's projectile
//! (`data/projectile_hits.json`, `tools/extract_projectile_hits.py`).
//!
//! A ranged normal attack whose projectile carries `HitBehaviour` /
//! `ScaleableHitBehaviour` components hits every target those behaviours
//! find, not only the trace target (rule-spec spec,
//! rule spec):
//!
//! * Projectile.DealProjectileReached runs each behaviour's
//!   OnProjectileReached; `_DealHitTraceTarget` runs only when
//!   SimpleProjectile `_alwaysHitTraceTargetInTheEnd` /
//!   `_alwaysHitTraceTargetWhenReached` (vslots 43 / 44).
//! * HitBehaviour.OnProjectileReached (`_onlyCheckHitWhenReachTarget`
//!   +0x89) / OnProjectileStop (`_onlyCheckHitWhenStop` +0x8a):
//!   Box2dPhysicsUtil.FindTargets over `_rangeToLoad` with the target
//!   options, then DealHitTarget for each (camouflage /
//!   `_exceptSource` / `_onlyTraceTarget` / `_exceptFlyCharacter` /
//!   `_exceptTraceTarget` gates -- the ones M1 accepts are all off) ->
//!   Projectile.DealHitTarget (CheckTargetAlreadyHitAndUpdate
//!   : the target's entry is `fixedPlayTime + _keepAlreadyHitTime`,
//!   -1 for a negative keep; CheckTargetAlreadyHit: already hit
//!   while the entry is negative or later than now).
//! * HitBehaviour.Init scales the range by the projectile
//!   blackboard `projectile_range` (literal resolved with
//!   scripts/runtime/resolve_81_literal.py --layout direct-tag ).
//! * ScaleableHitBehaviour.Init: `m_extraAtkScale` = bb
//!   `_atkScaleKey` (default `_atkScale`), the trace / exclude-trace scales =
//!   bb key (default 1), `m_isValid` = !MathUtil.IsZero(bb
//!   `_checkValidViaBBKey`) when that key is set; DealHitTarget
//!   does nothing while invalid, else OnBeforeHitTarget merges
//!   (BattleUtil.MergeScale = max(0, a * b)) the trace scale
//!   (target == traceTarget), the exclude scale (target != traceTarget) and
//!   the extra scale into 1 and hands it to
//!   Projectile.ApplyAtkScaleToDamageNode (overwrite false,
//!   one-shot false) -> AbstractBasicAttack.ApplyAtkScale
//!   (loaded-c): a new damage node of scale MergeScale(ability atk scale
//!   +0x1f0, s) replaces the registered one -- the ability scale itself is
//!   not changed, so every hit is `packet x s`.
//! * AdvancedMovement.DoCheckReached: a positive
//!   `m_delayAfterReached` schedules the stop that long after the reach
//!   (_UpdateAfterReach -> _ScheduleDeferredStop ->
//!   `<_ScheduleDeferredStop>b__82_0` -> Behaviour.Stop), else the
//!   projectile stops at once.
//!
//! What M1 does not host refuses the whole plan (`compile` Err): the
//! projectile then keeps its single-target hit and the caller records the
//! refusal.

use crate::component::TargetFilter;
use crate::fp::Fp;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

fn leaf() -> &'static BTreeMap<String, Value> {
    static D: OnceLock<BTreeMap<String, Value>> = OnceLock::new();
    D.get_or_init(|| {
        let v: Value = serde_json::from_str(crate::rule_data_str!("projectile_hits.json")).expect("data/projectile_hits.json");
        assert_eq!(v["schema"], "ak_game.projectile-hits.v1");
        v["assets"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default()
    })
}

/// One hitting behaviour, bound to the attack blackboard.
#[derive(Clone, Debug, PartialEq)]
pub struct HitStage {
    pub filter: TargetFilter,
    /// ScaleableHitBehaviour `m_isValid` (plain HitBehaviour: true).
    pub valid: bool,
    /// `m_atkScaleToTraceTgt` when `_applyAtkScaleTraceTgt`.
    pub trace: Option<Fp>,
    /// `m_atkScaleExcludeTraceTgt` when `_applyAtkScaleExcludeTraceTgt`.
    pub exclude: Option<Fp>,
    /// `m_extraAtkScale` when `_applyExtraAtkScale`.
    pub extra: Option<Fp>,
}

impl HitStage {
    /// OnBeforeHitTarget: the merged scale for one target.
    pub fn scale(&self, is_trace: bool) -> Fp {
        let merge = |a: Fp, b: Fp| a.mul(b).max(Fp::ZERO);
        let mut s = Fp::ONE;
        if let Some(t) = self.trace.filter(|_| is_trace) {
            s = merge(s, t);
        }
        if let Some(t) = self.exclude.filter(|_| !is_trace) {
            s = merge(s, t);
        }
        if let Some(t) = self.extra {
            s = merge(s, t);
        }
        s
    }
}

/// ChainLightningHitBehaviour (PC rule-spec) with its ChainedSelector: at the
/// reach (SelectorHitBehaviour.OnProjectileReached df1810 -> DoSelectTargetToHit
/// da9f50 at the projectile's map position) ChainedSelector.DoFindTargets
/// a1ca70 takes the nearest valid unit within the range of that point, then
/// up to `max_target - 1` times the nearest not yet chained unit within the
/// range of the last one (_GetNearestTargetIndex a1d430: squared distance,
/// equal distance -> the larger Entity virtual hook value, then the smaller
/// uid); `_HitTargets` daac60 then hits them in that order, the i-th (i > 0)
/// at MergeScale(previous, m_atkScale) (ApplyAtkScaleToDamageNode, overwrite).
#[derive(Clone, Debug, PartialEq)]
pub struct ChainHit {
    /// ChainedSelector.SetData a1d280: blackboard `max_target` (`chain.`
    /// prefix with the selector's `_useChainPrefix`), default `_maxTarget`.
    pub max_target: usize,
    /// Init daa240: `m_atkScale` = blackboard `atk_scale` (`chain.` prefix
    /// with the behaviour's `_useChainPrefix`), default `_atkScale`.
    pub atk_scale: Fp,
    pub filter: TargetFilter,
}

/// The hits of one projectile at its reach and at its stop.
#[derive(Clone, Debug, PartialEq)]
pub struct HitPlan {
    pub key: String,
    /// CircleRange collider radius (tiles).
    pub radius: Fp,
    /// A direct HitBehaviour can query an enabled root BoxCollider2D.
    pub root_box_half: Option<[f32; 2]>,
    pub reach: Vec<HitStage>,
    pub stop: Vec<HitStage>,
    /// AdvancedMovement `_delayAfterReached` (0: the stop follows the reach).
    pub stop_delay: Fp,
    /// SimpleProjectile `_alwaysHitTraceTargetInTheEnd` /
    /// `_alwaysHitTraceTargetWhenReached`: the trace target is hit at the
    /// reach when no behaviour hit it.
    pub trace_at_reach: bool,
    /// `_extraBuffsInTheEnd` buff keys (ActionController.OnProjectileStop
    ///  -> `_AttachExtraBuffWhenStop`, packed body):
    /// delivered by the shared ActionController Host.
    pub extra_buffs: Vec<String>,
    pub extra_payload: Result<Option<std::sync::Arc<crate::projectile_stop_buffs::Plan>>,String>,
    /// The blackboard keys the plan read.
    pub reads: Vec<String>,
    /// ChainLightningHitBehaviour: the reach hits the chain instead of `reach`.
    pub chain: Option<ChainHit>,
    /// SimpleProjectile `_keepAlreadyHitTime`: a hit target's entry is
    /// `fixedPlayTime + keep` (negative: forever); it is not hit again while
    /// the entry is negative or later than now.
    pub keep: Fp,
}

/// Whether `key` carries hit behaviours at all.
pub fn has_hits(key: &str) -> bool {
    leaf().get(key).is_some_and(|a| a["hits"].as_array().is_some_and(|h| !h.is_empty()))
}

pub(crate) fn has_root_hit_box(key: &str) -> bool {
    leaf().get(key).is_some_and(|a| a.get("root_hit_box").is_some())
}

fn b(v: &Value) -> bool {
    v.as_i64().is_some_and(|x| x != 0) || v.as_bool() == Some(true)
}

/// Bind the plan of projectile `key` against the attack blackboard `bb`
/// (key -> value, the `attack@` prefix already stripped). Ok(None): no hit
/// behaviour (the trace target alone, as before).
pub fn compile(key: &str, bb: &dyn Fn(&str) -> Option<f64>) -> Result<Option<HitPlan>, String> {
    let Some(a) = leaf().get(key) else { return Ok(None) };
    let hits = a["hits"].as_array().cloned().unwrap_or_default();
    if hits.is_empty() {
        return Ok(None);
    }
    let mut reads = Vec::new();
    let mut look = |k: &str| -> Option<f64> {
        if !reads.iter().any(|r: &String| r == k) {
            reads.push(k.to_string());
        }
        bb(k)
    };
    if a["projectile_class"].as_str() != Some("SimpleProjectile") {
        return Err(format!("projectile {key}: class {:?}", a["projectile_class"].as_str()));
    }
    let p = &a["projectile"];
    // GetMaxHitNum: `_hitNumType` 2 (INFINITY) only -- a limited count would
    // depend on the physics query order.
    if p["_hitNumType"].as_i64() != Some(2) || b(&p["_getMaxHitNumFromBB"]) || b(&p["_limitedMaxHitNumToSourceBlockedCnt"]) {
        return Err(format!("projectile {key}: limited hit number"));
    }
    if b(&p["_stopAfterFirstHit"]) || b(&p["_stopWhenSourceInvalid"]) {
        return Err(format!("projectile {key}: stop after first hit / source invalid"));
    }
    // CheckTargetAlreadyHitAndUpdate is read for the
    // `_keepAlreadyHitTime` entry only; the `_canHitSameTargetMultipleTimes`
    // branch is not.
    if b(&p["_canHitSameTargetMultipleTimes"]) {
        return Err(format!("projectile {key}: _canHitSameTargetMultipleTimes not hosted"));
    }
    let keep = p["_keepAlreadyHitTime"].as_f64().unwrap_or(0.0);
    let root_box_half = if let Some(raw) = a.get("root_hit_box") {
        let positive = |axis: usize| raw["size"][axis].as_f64()
            .map(|v| v as f32).filter(|v| v.is_finite() && *v > 0.0);
        let [Some(width), Some(height)] = [positive(0), positive(1)] else {
            return Err(format!("projectile {key}: invalid BoxCollider2D size"));
        };
        if raw["class"] != "BoxCollider2D" || raw["enabled"] != true
            || raw["offset"] != serde_json::json!([0.0, 0.0])
            || raw["scale"] != serde_json::json!([1.0, 1.0, 1.0])
            || raw["rotation"] != serde_json::json!([0.0, 0.0, 0.0, 1.0])
            || raw["edge_radius"].as_f64() != Some(0.0)
            || a["movement"]["class"] != "ParacurveMovement"
            || !matches!(crate::projectile_motion::spec(key), Ok(crate::projectile_motion::Spec::Paracurve(_)))
            || hits.len() != 1 || hits[0]["class"] != "HitBehaviour"
        {
            return Err(format!("projectile {key}: direct reach BoxCollider2D contract"));
        }
        Some([width * 0.5, height * 0.5])
    } else { None };
    let radius = match (a["radius"].as_f64(), a["radius_offset"].as_array()) {
        (Some(r), Some(o)) if o.iter().all(|x| x.as_f64() == Some(0.0)) => r,
        _ if root_box_half.is_some() => 0.0,
        _ => return Err(format!("projectile {key}: no single CircleCollider2D at offset 0")),
    };
    let cr = &a["ranges"]["CircleRange"];
    if b(&cr["_extendable"]) || b(&cr["_useBlackboardRangeId"]) {
        return Err(format!("projectile {key}: CircleRange _extendable / _useBlackboardRangeId"));
    }
    // HitBehaviour.Init: `projectile_range` rescales the range.
    if look("projectile_range").is_some() {
        return Err(format!("[STUB 0x060150fd] projectile {key}: blackboard projectile_range range scale not applied"));
    }
    let mut reach = Vec::new();
    let mut stop = Vec::new();
    let mut chain = None;
    for h in &hits {
        if h["class"].as_str() == Some("ChainLightningHitBehaviour") {
            if hits.len() != 1 {
                return Err(format!("projectile {key}: ChainLightningHitBehaviour with other hit behaviours"));
            }
            let f = &h["fields"];
            let allowed = ["_atkScale", "_firstPeriod", "_ignoreRangeScale", "_intervalBbKey", "_onlyCheckHitWhenReachTarget", "_selector", "_useChainPrefix"];
            if let Some(k) = f.as_object().into_iter().flatten().map(|(k, _)| k).find(|k| !allowed.contains(&k.as_str())) {
                return Err(format!("projectile {key}: ChainLightningHitBehaviour {k}"));
            }
            // OnTick daa9c0 (periodic re-selection) only with an interval.
            if !b(&f["_onlyCheckHitWhenReachTarget"]) || f["_intervalBbKey"].as_str().is_some_and(|k| look(k).is_some()) {
                return Err(format!("projectile {key}: ChainLightningHitBehaviour periodic / stop hits not hosted"));
            }
            let sel = &a["selectors"]["ChainedSelector"];
            if let Some(k) = sel.as_object().into_iter().flatten().map(|(k, _)| k)
                .find(|k| !matches!(k.as_str(), "_targetSide" | "_targetMotion" | "_targetCategory" | "_useChainPrefix" | "_maxTarget" | "_ignoreTargetFree")) {
                return Err(format!("projectile {key}: ChainedSelector {k}"));
            }
            let side = sel["_targetSide"].as_i64().unwrap_or(0);
            if side != 2 || sel["_targetCategory"].as_i64() != Some(1) {
                return Err(format!("projectile {key}: ChainedSelector target side {side} / category {:?}", sel["_targetCategory"].as_i64()));
            }
            let pre = |p: bool, k: &str| if p { format!("chain.{k}") } else { k.to_string() };
            // 假设：the literal keys are `max_target` / `atk_scale` (the trait
            // blackboards name attack@max_target / attack@chain.max_target).
            let max = look(&pre(b(&sel["_useChainPrefix"]), "max_target")).unwrap_or(sel["_maxTarget"].as_f64().unwrap_or(0.0));
            if max < 1.0 || max.fract() != 0.0 {
                return Err(format!("projectile {key}: chain max_target {max}"));
            }
            let scale = look(&pre(b(&f["_useChainPrefix"]), "atk_scale")).unwrap_or(f["_atkScale"].as_f64().unwrap_or(0.0));
            chain = Some(ChainHit {
                max_target: max as usize,
                atk_scale: Fp::from_data(scale),
                filter: TargetFilter { same_side: false, side_any: false, motion: sel["_targetMotion"].as_i64().unwrap_or(0), category: 1, tf: !b(&sel["_ignoreTargetFree"]), atf: true, selective: None },
            });
            continue;
        }
        let class = h["class"].as_str().unwrap_or("");
        let f = &h["fields"];
        let scaleable = match class {
            "HitBehaviour" => false,
            "ScaleableHitBehaviour" => true,
            other => return Err(format!("projectile {key}: {other} not hosted")),
        };
        let allowed = [
            "_goThroughWall", "_ignoreCamouflage", "_onlyCheckHitWhenReachTarget", "_onlyCheckHitWhenStop", "_rangeToLoad", "_targetOptions",
            "_atkScale", "_atkScaleKey", "_applyExtraAtkScale", "_applyAtkScaleTraceTgt", "_atkScaleKeyTraceTgt", "_checkValidViaBBKey",
            "_applyAtkScaleExcludeTraceTgt", "_atkScaleKeyExcludeTraceTgt",
        ];
        if let Some(k) = f.as_object().into_iter().flatten().map(|(k, _)| k).find(|k| !allowed.contains(&k.as_str())) {
            return Err(format!("projectile {key}: {class} {k}"));
        }
        // DealHitTarget: `_ignoreCamouflage` 0 skips camouflaged
        // targets; M1 does not track Entity.isCamouflage.
        if !b(&f["_ignoreCamouflage"]) {
            return Err(format!("projectile {key}: {class} camouflage check"));
        }
        let direct_box = root_box_half.is_some() && f["_rangeToLoad"].is_null()
            && b(&f["_onlyCheckHitWhenReachTarget"]) && !b(&f["_onlyCheckHitWhenStop"]);
        if !direct_box && f["_rangeToLoad"].as_str() != Some("CircleRange") {
            return Err(format!("projectile {key}: {class} range {:?}", f["_rangeToLoad"].as_str()));
        }
        let o = &f["_targetOptions"];
        if let Some(k) = o.as_object().into_iter().flatten().map(|(k, _)| k).find(|k| !matches!(k.as_str(), "targetSide" | "targetMotion" | "targetCategory" | "enableAdvancedOptions")) {
            return Err(format!("projectile {key}: {class} target option {k}"));
        }
        let side = o["targetSide"].as_i64().unwrap_or(0);
        if (side != 1 && side != 2) || o["targetCategory"].as_i64() != Some(1) {
            return Err(format!("projectile {key}: {class} target side {side} / category {:?}", o["targetCategory"].as_i64()));
        }
        let adv = b(&o["enableAdvancedOptions"]);
        let filter = TargetFilter { same_side: side == 1, side_any: false, motion: o["targetMotion"].as_i64().unwrap_or(0), category: 1, tf: adv, atf: adv , selective: None };
        let mut st = HitStage { filter, valid: true, trace: None, exclude: None, extra: None };
        if scaleable {
            let s = |k: &str| f[k].as_str().filter(|s| !s.is_empty()).map(str::to_string);
            let base = f["_atkScale"].as_f64().unwrap_or(0.0);
            // Init reads the extra scale unconditionally.
            let extra = match s("_atkScaleKey") { Some(k) => look(&k).unwrap_or(base), None => base };
            if b(&f["_applyExtraAtkScale"]) {
                st.extra = Some(Fp::from_data(extra));
            }
            if b(&f["_applyAtkScaleTraceTgt"]) {
                st.trace = Some(Fp::from_data(s("_atkScaleKeyTraceTgt").and_then(|k| look(&k)).unwrap_or(1.0)));
            }
            if b(&f["_applyAtkScaleExcludeTraceTgt"]) {
                st.exclude = Some(Fp::from_data(s("_atkScaleKeyExcludeTraceTgt").and_then(|k| look(&k)).unwrap_or(1.0)));
            }
            if let Some(k) = s("_checkValidViaBBKey") {
                st.valid = look(&k).is_some_and(|v| Fp::from_data(v) != Fp::ZERO);
            }
        }
        match (b(&f["_onlyCheckHitWhenReachTarget"]), b(&f["_onlyCheckHitWhenStop"])) {
            (true, false) => reach.push(st),
            (false, true) => stop.push(st),
            _ => return Err(format!("projectile {key}: {class} neither / both reach and stop (contact hits not hosted)")),
        }
    }
    let mv = &a["movement"];
    let stop_delay = if stop.iter().any(|s| s.valid) || a["extra_buffs_in_the_end"].as_array().is_some_and(|v|!v.is_empty()) {
        if mv["class"].as_str() != Some("AdvancedMovement") {
            return Err(format!("projectile {key}: stop hits with movement {:?}", mv["class"].as_str()));
        }
        if b(&mv["_comeBack"]) || mv["_delayToReachAfterHit"].as_f64().unwrap_or(0.0) != 0.0 {
            return Err(format!("projectile {key}: AdvancedMovement comeback / delay to reach after hit"));
        }
        if look("projectile_delay_time").is_some() {
            return Err(format!("projectile {key}: blackboard projectile_delay_time (AdvancedMovement delay) not read"));
        }
        Fp::from_data(mv["_delayAfterReached"].as_f64().unwrap_or(0.0).max(0.0))
    } else { Fp::ZERO };
    let stages = reach.iter().filter(|s| s.valid).count() + stop.iter().filter(|s| s.valid).count();
    if stages > 1 && keep != 0.0 {
        return Err(format!("projectile {key}: _keepAlreadyHitTime {keep} with several hit stages"));
    }
    let trace_at_reach = b(&p["_alwaysHitTraceTargetInTheEnd"]) || b(&p["_alwaysHitTraceTargetWhenReached"]);
    // A ScaleableHitBehaviour replaces the registered damage node
    // (ApplyAtkScaleToDamageNode, one-shot false); a later plain hit (the
    // trace target hit, a plain HitBehaviour) would use the replaced node,
    // whose carry-over M1 does not model.
    let scaled = hits.iter().any(|h| h["class"].as_str() == Some("ScaleableHitBehaviour"));
    if scaled && (trace_at_reach || hits.iter().any(|h| h["class"].as_str() == Some("HitBehaviour"))) {
        return Err(format!("projectile {key}: plain hit after a ScaleableHitBehaviour (replaced damage node carry-over) not hosted"));
    }
    Ok(Some(HitPlan {
        key: key.to_string(),
        radius: Fp::from_data(radius),
        root_box_half,
        reach,
        stop,
        stop_delay,
        trace_at_reach,
        keep: Fp::from_data(keep),
        chain,
        extra_buffs: a["extra_buffs_in_the_end"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        extra_payload: if a["extra_buffs_in_the_end"].as_array().is_some_and(|v|!v.is_empty()) && crate::projectile_stop_buffs::controller(key).is_none() {
            Err(format!("[STUB 0x06011723] projectile {key}: serialized extra Buff controller missing"))
        } else {crate::projectile_stop_buffs::compile(key, bb, true)},
        reads,
    }))
}

/// The `_projectileKey`s of the RangedAttack objects under an operator's
/// `Modes/Default/Body/Attack` (leaf `operators`).
pub fn default_attack_keys(char_id: &str) -> Vec<String> {
    static D: OnceLock<BTreeMap<String, Vec<String>>> = OnceLock::new();
    let m = D.get_or_init(|| {
        let v: Value = serde_json::from_str(crate::rule_data_str!("projectile_hits.json")).expect("data/projectile_hits.json");
        v["operators"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect())).collect()).unwrap_or_default()
    });
    m.get(char_id).cloned().unwrap_or_default()
}

/// Trait texts whose whole effect is the normal attack projectile's hit
/// behaviours (character_table `description`, rendered).
pub const AREA_TRAITS: [&str; 3] = [
    "攻击造成群体法术伤害",
    "攻击造成群体物理伤害",
    "攻击对小范围的地面敌人造成两次物理伤害（第二次为余震，伤害降低至攻击力的一半）",
];

/// The operator inputs of `operator`.
pub struct OperatorInput<'a> {
    pub char_id: &'a str,
    /// The projectile M1 fires for the normal attack (`prefab::op_projectile`).
    pub fired: Option<&'a str>,
    /// The active trait candidate (`prefabKey`, blackboard).
    pub trait_cand: Option<&'a Value>,
    /// Rendered trait text.
    pub trait_text: &'a str,
    /// The Default mode attack's damage type is MAGICAL.
    pub magical: bool,
    /// (label, candidate) of every active talent candidate.
    pub talents: Vec<(String, &'a Value)>,
    /// (label, level blackboard) of the selected skill.
    pub skill: Option<(String, &'a Value)>,
}

/// What `operator` decided.
#[derive(Debug)]
pub struct OperatorHits {
    /// Ok(Some): the fired projectile's hits; Ok(None): it has none; Err:
    /// refused (the projectile keeps its trace-target hit).
    pub plan: Result<Option<std::sync::Arc<HitPlan>>, String>,
    /// Ok(true): the trait text is one of `AREA_TRAITS` and is exactly the
    /// plan; Ok(false): not such a text; Err: such a text the plan does not
    /// carry.
    pub trait_covered: Result<bool, String>,
}

fn bb_entries(bb: &Value) -> Vec<(String, f64)> {
    bb.as_array().into_iter().flatten().filter_map(|e| Some((e["key"].as_str()?.to_ascii_lowercase(), e["value"].as_f64().unwrap_or(0.0)))).collect()
}

/// The trait candidate's Talent object (`Talents/<prefabKey>`, a trait the
/// Character treats as a talent: Character.get_traitAsTalent,
/// `_AssignTrait` returns early) writes its `attack@` keys into
/// the Default attack blackboard (Talent.GenerateAttackBlackboard: a
/// negative `_attackBlackboardModeIndex` -> every mode, else that mode).
/// Hosted shape: one Talent (`_attackBlackboardModeIndex` -1, or the index
/// of the Default mode) + one EmptyAbility, nothing else.
fn trait_writes_default_attack(char_id: &str, cand: &Value) -> Result<(), String> {
    talent_object_writes_default_attack(char_id, cand, "trait", true)
}

/// The Talent component of the candidate's object `Talents/<prefabKey>`
/// writes the candidate's `attack@` keys into the Default attack blackboard
/// (Talent.GenerateAttackBlackboard, the rule above). `bare`: the object
/// may hold nothing but the Talent and one EmptyAbility (the trait shape);
/// otherwise its abilities are the talent compiler's and only the Talent
/// component is read here. A Talent subclass refuses (its own override is
/// not read).
fn talent_object_writes_default_attack(char_id: &str, cand: &Value, what: &str, bare: bool) -> Result<(), String> {
    let key = cand["prefabKey"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| format!("{what} has no prefabKey (not a talent object)"))?;
    // [STUB Talent.GenerateAttackBlackboard] The equipped replacement owns
    // its resource object and writes the selected upgraded candidate board.
    let objs = crate::opcomp::talent_objects(cand, char_id, key).ok_or_else(|| format!("{what} object Talents/{key} not extracted"))?;
    if !objs.mode_comps.is_empty() {
        return Err(format!("{what} object Talents/{key}: per-mode copies not hosted"));
    }
    let mut talent = None;
    for c in &objs.comps {
        match (c.kind.as_str(), c.class.as_str()) {
            // SkillInfluencedTalent overrides only GetSkillBlackboardFromRawData
            // 9ec100 (the prefixed skill blackboard); Talent.GenerateAttackBlackboard
            // 9ecff0 makes no virtual call, so its attack blackboard is Talent's
            // (halo / pasngr trait objects, PC rule-spec).
            ("talent", "Talent" | "SkillInfluencedTalent") if talent.is_none() => talent = Some(c),
            ("talent", cl) => return Err(format!("{what} object Talents/{key}: talent {cl} not hosted")),
            ("ability", "EmptyAbility") if c.opts.keys().all(|k| matches!(k.as_str(), "_attachPassiveBuffsOnDummy" | "_interruptAbilityOnDetach")) => {}
            _ if !bare => {}
            (k, cl) => return Err(format!("{what} object Talents/{key}: {k} {cl} not hosted")),
        }
    }
    let t = talent.ok_or_else(|| format!("{what} object Talents/{key}: no Talent"))?;
    if let Some(k) = t.opts.keys().find(|k| !matches!(k.as_str(), "m_Enabled" | "_attackBlackboardModeIndex" | "_defaultModeIndex")) {
        return Err(format!("{what} object Talents/{key}: Talent {k} not hosted"));
    }
    // `_attackBlackboardModeIndex` absent = 0 (the serialized default).
    let idx = t.opt_i64("_attackBlackboardModeIndex");
    if idx >= 0 && crate::opcomp::data().modes.get(char_id).and_then(|m| m.get(idx as usize)).map(String::as_str) != Some("Default") {
        return Err(format!("{what} object Talents/{key}: attack blackboard mode {idx} is not Default"));
    }
    Ok(())
}

/// Review round 3: bind an operator's normal-attack projectile plan to its
/// attack blackboard and check an area trait text against it.
///
/// The attack blackboard holds the `attack@` keys of the trait and talent
/// candidates whose Talent object writes the Default attack blackboard
/// (`talent_object_writes_default_attack`); a key the plan reads that the
/// skill level, an unhosted object or two writers would supply refuses --
/// no value is assumed 假设：.
pub fn operator(i: &OperatorInput) -> OperatorHits {
    let none = OperatorHits { plan: Ok(None), trait_covered: Ok(false) };
    let in_family = AREA_TRAITS.contains(&i.trait_text);
    let covered_err = |e: &str| if in_family { Err(e.to_string()) } else { Ok(false) };
    let Some(key) = i.fired.filter(|k| has_hits(k)) else {
        return OperatorHits { trait_covered: covered_err("the normal attack fires no projectile with hit behaviours"), ..none };
    };
    let defaults = default_attack_keys(i.char_id);
    if defaults.len() != 1 || defaults[0] != key {
        let e = format!("projectile {key} is not the Default mode attack's ({defaults:?})");
        return OperatorHits { trait_covered: covered_err(&e), plan: Err(e) };
    }
    let trait_bb = i.trait_cand.map(|c| bb_entries(&c["blackboard"])).unwrap_or_default();
    let writer = i.trait_cand.map(|c| trait_writes_default_attack(i.char_id, c));
    let mut bb: BTreeMap<String, f64> = BTreeMap::new();
    let mut foreign: Vec<(String, String)> = Vec::new();
    for (k, v) in &trait_bb {
        if let Some(a) = k.strip_prefix("attack@") {
            match &writer {
                Some(Ok(())) => { bb.insert(a.to_string(), *v); }
                Some(Err(e)) => foreign.push((a.to_string(), format!("trait ({e})"))),
                None => {}
            }
        }
    }
    // Talent objects write their candidates' attack@ keys by the same
    // Talent.GenerateAttackBlackboard rule; a key two writers name refuses
    // when read (the write order across trait / talents is not read).
    let mut writers: BTreeMap<String, usize> = bb.keys().map(|k| (k.clone(), 1)).collect();
    for (label, cand) in &i.talents {
        let w = talent_object_writes_default_attack(i.char_id, cand, &format!("talent {label}"), false);
        for (k, v) in bb_entries(&cand["blackboard"]) {
            let Some(a) = k.strip_prefix("attack@") else { continue };
            match &w {
                Ok(()) => {
                    let n = writers.entry(a.to_string()).or_insert(0);
                    *n += 1;
                    if *n == 1 {
                        bb.insert(a.to_string(), v);
                    } else {
                        bb.remove(a);
                        foreign.push((a.to_string(), format!("talent {label} (a second attack blackboard writer)")));
                    }
                }
                Err(e) => foreign.push((a.to_string(), format!("talent {label} ({e})"))),
            }
        }
    }
    if let Some((label, sb)) = &i.skill {
        for (k, _) in bb_entries(sb) {
            // [STUB GenerateAttackBlackboard] Bare operands belong to the
            // skill's own ability; only attack@ names write a normal attack.
            if let Some(k) = k.strip_prefix("attack@") {
                foreign.push((k.to_string(), format!("skill {label}")));
            }
        }
    }
    let mut plan = match compile(key, &|k| bb.get(k).copied()) {
        Ok(Some(p)) => p,
        Ok(None) => return none,
        Err(e) => return OperatorHits { trait_covered: covered_err(&e), plan: Err(e) },
    };
    if let Some((k, src)) = foreign.iter().find(|(k, _)| plan.reads.contains(k)) {
        let e = format!("projectile {key}: {src} key {k} feeds the hit plan; its attack blackboard merge is not hosted");
        return OperatorHits { trait_covered: covered_err(&e), plan: Err(e) };
    }
    plan.extra_payload=plan.extra_payload.and_then(|p| {
        p.map(|p| {let mut p=(*p).clone();crate::projectile_stop_buffs::bind_attack(&mut p,i.char_id,key,&i.talents,&|k|bb.get(k).copied())?;Ok(std::sync::Arc::new(p))}).transpose()
    });
    let trait_covered = if in_family { trait_matches(i, &plan, &trait_bb) } else { Ok(false) };
    OperatorHits { plan: Ok(Some(std::sync::Arc::new(plan))), trait_covered }
}

/// The area trait text vs the bound plan: every trait key is an `attack@`
/// key the plan read; 群体 = one valid hit stage at scale 1; 两次 / 余震 /
/// 一半 = a valid reach stage at scale 1 then a valid stop stage at scale
/// 0.5 for non-trace targets, both ground-only (地面).
fn trait_matches(i: &OperatorInput, plan: &HitPlan, trait_bb: &[(String, f64)]) -> Result<bool, String> {
    if let Some((k, _)) = trait_bb.iter().find(|(k, _)| !k.strip_prefix("attack@").is_some_and(|a| plan.reads.iter().any(|r| r == a))) {
        return Err(format!("trait key {k} is not read by the hit plan"));
    }
    let magical = i.trait_text.contains("法术");
    if magical != i.magical {
        return Err(format!("trait damage type (magical {magical}) differs from the attack's (magical {})", i.magical));
    }
    let v: Vec<(&HitStage, bool)> = plan.reach.iter().filter(|s| s.valid).map(|s| (s, false)).chain(plan.stop.iter().filter(|s| s.valid).map(|s| (s, true))).collect();
    if v.iter().any(|(s, _)| s.filter.same_side) {
        return Err("a hit stage targets the owner's side".into());
    }
    let ok = if i.trait_text.contains("两次") {
        v.len() == 2 && !v[0].1 && v[1].1
            && v[0].0.scale(false) == Fp::ONE && v[1].0.scale(false) == Fp::from_data(0.5)
            && v.iter().all(|(s, _)| s.filter.motion == 1)
    } else {
        v.len() == 1 && v[0].0.scale(false) == Fp::ONE && v[0].0.scale(true) == Fp::ONE
    };
    if ok { Ok(true) } else { Err(format!("projectile {}: hit stages do not match the trait text", plan.key)) }
}

/// Review round 3: an enemy's normal-attack projectile plan. The enemy
/// attack blackboard is not built by M1; a plan key that the enemy's
/// talent blackboard names as `attack@<key>` refuses, other keys read as
/// absent 假设：.
pub fn enemy(key: &str, talent_bb: &[(String, f64, Option<String>)]) -> Result<Option<std::sync::Arc<HitPlan>>, String> {
    let Some(plan) = compile(key, &|_| None)? else { return Ok(None) };
    let named = |k: &str| talent_bb.iter().any(|(t, _, _)| t.to_ascii_lowercase().rsplit_once("attack@").is_some_and(|(_, a)| a == k));
    if let Some(k) = plan.reads.iter().find(|k| named(k)) {
        return Err(format!("projectile {key}: enemy talent attack@{k} feeds the hit plan; the enemy attack blackboard is not built"));
    }
    Ok(Some(std::sync::Arc::new(plan)))
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;

    #[test]
    fn wisdel_projectile_reach_and_aftershock() {
        let bb = |k: &str| match k { "append_atk_scale" => Some(0.5), "enable_third_attack" => Some(0.0), _ => None };
        let p = compile("projectile_chr_wisdel_default", &bb).unwrap().unwrap();
        assert_eq!(p.reach.len(), 1);
        assert_eq!(p.stop.len(), 2);
        // Reach: no extra scale, trace scale main_atk_scale default 1.
        assert_eq!(p.reach[0].scale(true), Fp::ONE);
        assert_eq!(p.reach[0].scale(false), Fp::ONE);
        // Aftershock: append_atk_scale 0.5 for every target.
        assert!(p.stop[0].valid);
        assert_eq!(p.stop[0].scale(false), Fp::from_data(0.5));
        assert_eq!(p.stop[0].scale(true), Fp::from_data(0.5));
        // Third hit: enable_third_attack 0 -> invalid.
        assert!(!p.stop[1].valid);
        assert_eq!(p.stop_delay, Fp::from_data(0.15000000596046448));
        assert_eq!(p.radius, Fp::from_data(0.8999999761581421));
        assert_eq!(p.extra_buffs, vec!["wisdel_t_1[projectile_shock]".to_string()]);
        assert!(p.reads.contains(&"append_atk_scale".to_string()) && p.reads.contains(&"enable_third_attack".to_string()));
    }

    #[test]
    fn artillery_projectile_is_one_reach_area() {
        let p = compile("projectile_meteo", &|_| None).unwrap().unwrap();
        assert_eq!(p.reach.len(), 1);
        assert!(p.stop.is_empty());
        assert_eq!(p.radius, Fp::ONE);
        assert!(p.trace_at_reach);
        assert_eq!(p.reach[0].scale(true), Fp::ONE);
    }

    #[test]
    fn projectile_range_blackboard_refuses() {
        let e = compile("projectile_meteo", &|k| (k == "projectile_range").then_some(1.5)).unwrap_err();
        assert!(e.contains("[STUB 0x060150fd]"), "{e}");
    }
}
