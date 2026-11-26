//! A6 g9j: talent `RangedAttack` objects whose only caster is a
//! `TriggerAbilityUseSelectorMergeBB` node (token_10053_radian_tower3
//! `Talents/1/PrismAttack`, cast by the `token_radian_tower3_t[link_buff]`
//! ON_BUFF_TRIGGER graph of the sibling `LinkAura`).
//!
//! Native reading (PC rule-spec, rule spec):
//! * `Nodes.TriggerAbilityUseSelectorMergeBB.Execute` (token
//!   ): owner = GetActionTarget(`_sourceType`) as Entity, target =
//!   GetActionTarget(`_targetType`); either null -> false. `_checkSrcCastable`
//!   -> owner.inAbnormalState -> false. searchName =
//!   blackboard.GetStringOrDefault(<literal>, `_abilityName`), empty -> false;
//!   TryFindFirstAttachedAbility fails -> false. `ability.blackboard.Assign(
//!   blackboard)` (the whole context Buff blackboard is merged into the
//!   ability blackboard), dead ability -> false, selector (virtual hook) null ->
//!   false, `_checkAbilityIsReady` -> isReady (virtual hook) else false.
//!   `_castDirectly` false and `_excludeTarget` false: selector.FindTargets(
//!   target), CastToTarget(t, 0, true) for each found target; returns true.
//! * `AdvancedSelectorWithInstanceUid.OnPostFilter`: a non-empty
//!   `_blackboardKey` whose ability-blackboard string parses as int removes
//!   every candidate whose instanceUid (+0x18) differs, then runs
//!   AdvancedSelector.OnPostFilter. A missing/unparsable string applies no
//!   uid filter.
//! * `Nodes.UpdateAbilityCoolDown.Execute`: owner as Unit;
//!   TryFindFirstAttachedAbility(`_abilityName`) fails -> false;
//!   `_useNewPeriod` false -> ResetCooldown(`_waitFirstPeriod`) (klass[2]
//!   +0x120); returns true.
//! * `Nodes.ModifyAbilityBlackboard.Execute`: `_useOtherAbility`
//!   -> owner = GetActionTarget(`_abilityOwnerType`) as Entity, searchName as
//!   above, TryFindFirstAttachedAbility; empty `_blackboardKeys` / null
//!   ability / null ability blackboard -> false; `_assignString` with empty
//!   `_fromBlackboardKeys` -> ability.blackboard.Assign(key, `_stringValue`);
//!   `_isUpdateSelector` -> selector refresh (virtual hook); returns true.
//! * `Nodes.AssignUidToBlackBoard.Execute` reads `_targetType`,
//!   `_blackBoardKey` and `_assignAsInt` only; `_buffKey` is not read.
//! * `Nodes.EmitProjectile.Execute` in a Buff context
//!   (`_sourceType` BUFF_SOURCE): ability = Buff.ability; RegisterActions(
//!   `_ev`, `_actions`, append,...) and RegisterBuffs(`_buffDataList`).
//!   `AuraAbility.GetProjectileActions` / `GetActiveBuffs`
//!   return null (only the xLua hotfix bridge, absent here), so an emit
//!   with null `_actions` and empty `_buffDataList` from an AuraAbility Buff
//!   carries no battle payload (presentation only).
//!
//! The scope below is entered only while a predefined unit whose prefab owns
//! such a talent RangedAttack is compiled (predefined.rs), so every other
//! template keeps its previous compile result and refusal text.
use crate::{data::DamageType, fp::Fp, nodes::{Op, Role}, prefab::{Comp, EnemyPrefab},
    selector_runtime::SelectorSpec};
use serde_json::Value;
use std::{cell::{Cell, RefCell}, sync::Arc};

thread_local! {
    static SCOPE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static AURA: Cell<bool> = const { Cell::new(false) };
}

/// Restores the previous scope on drop.
pub(crate) struct Scope(Vec<String>);
impl Scope {
    pub(crate) fn enter(names: Vec<String>) -> Self {
        Scope(SCOPE.with(|s| std::mem::replace(&mut *s.borrow_mut(), names)))
    }
}
impl Drop for Scope {
    fn drop(&mut self) { let old = std::mem::take(&mut self.0); SCOPE.with(|s| *s.borrow_mut() = old); }
}

pub(crate) fn in_scope(name: &str) -> bool { SCOPE.with(|s| s.borrow().iter().any(|n| n == name)) }
fn active() -> bool { SCOPE.with(|s| !s.borrow().is_empty()) }

/// Compile `f` (an AuraAbility's Buff binding) with the AuraAbility
/// projectile payload contract (GetProjectileActions / GetActiveBuffs null).
pub(crate) fn with_aura<T>(f: impl FnOnce() -> T) -> T {
    let old = AURA.with(|c| c.replace(true));
    let out = f();
    AURA.with(|c| c.set(old));
    out
}

fn under_talent(path: &str) -> bool { path.split('/').any(|s| s == "Talent" || s == "Talents") }

/// TryFindFirstAttachedAbility searchName: `_metadata.namedAsAlias`, else
/// the GameObject name (g9g SPEC: 72fda0).
pub(crate) fn search_name(c: &Comp) -> String {
    c.alias.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| c.path.rsplit('/').next().unwrap_or(&c.path).to_string())
}

/// Names of talent RangedAttack objects of `p` that a
/// TriggerAbilityUseSelectorMergeBB node of one of `p`'s own Buff templates
/// names. Only these get the selector-cast Host.
pub(crate) fn scan(p: &EnemyPrefab) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                // nodes.rs class_of: assembly suffix and nested-type prefix stripped.
                let class = m.get("$type").and_then(|t| t.as_str()).and_then(|t| t.split(',').next()).and_then(|t| t.rsplit('+').next());
                if class == Some("TriggerAbilityUseSelectorMergeBB") {
                    if let Some(n) = m.get("_abilityName").and_then(|n| n.as_str()).filter(|n| !n.is_empty()) { out.push(n.to_string()); }
                }
                m.values().for_each(|x| walk(x, out));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut named = Vec::new();
    for c in &p.comps {
        for b in c.buffs.values().flatten() {
            if let Some(body) = crate::prefab::template_info(&b.template).and_then(|t| t.body.as_ref()) { walk(body, &mut named); }
        }
    }
    let mut out: Vec<String> = p.comps.iter()
        .filter(|c| c.kind == "ability" && c.class == "RangedAttack" && under_talent(&c.path))
        .map(search_name).filter(|n| named.contains(n)).collect();
    out.sort();
    out.dedup();
    out
}

/// Cooldown source of `AbilityStandard.get_cooldown` (attack_timing.rs:
/// , `_timeMode` 0 = the owner's attack time; 3 = the authored
/// `_cooldownKey` / `_cooldown`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Period { AttackTime, Fixed(Fp) }

#[derive(Clone, Debug)]
pub struct Plan {
    pub name: String,
    pub path: String,
    /// The AdvancedSelector part of the authored selector, unlimited count;
    /// the authored count is applied after the instance-uid filter.
    pub selector: Arc<SelectorSpec>,
    pub uid_key: Option<String>,
    pub max: usize,
    pub dtype: DamageType,
    pub scale: Fp,
    pub period: Period,
    /// `_activeBuffs`, added to each hit target, source the owner.
    pub buffs: Vec<crate::component::CBuff>,
}

/// The talent RangedAttack at `path` (component.rs compile_prefab, only for
/// names in scope). Unread options refuse.
pub(crate) fn compile_ability(p: &EnemyPrefab, a: &Comp, path: &str, bb: &dyn Fn(&str) -> Option<f64>, bb_known: bool) -> Result<Plan, String> {
    let name = search_name(a);
    if !in_scope(&name) { return Err(format!("{name}: no TriggerAbilityUseSelectorMergeBB caster")); }
    // Shape read from token_10053_radian_tower3 (predefined_prefabs.json);
    // every other timing / payload option is unread here.
    for k in ["_elementDamageType", "_extraDamageType", "_useDynamicAttackType", "_selectTargetTiming", "_hitEffectAtTarget"] {
        if a.opt_i64(k) != 0 { return Err(format!("talent selector cast {k} not hosted")); }
    }
    if a.opt_f64("_epDamageRatio") != 0. { return Err("talent selector cast _epDamageRatio not hosted".into()); }
    if a.opt_i64("_attackType") != 1 { return Err("talent selector cast non-normal attack type".into()); }
    if a.opt_i64("_selectTargetSource") != 1 { return Err("talent selector cast _selectTargetSource != 1 (own selector)".into()); }
    if !a.nodes.is_empty() || a.buffs.iter().any(|(k, v)| k != "_activeBuffs" && !v.is_empty()) {
        return Err("talent selector cast extra actions / buff lists".into());
    }
    let dtype = match a.opt_i64("_damageType") { 1 => DamageType::Physical, 2 => DamageType::Magical, 3 => DamageType::True, _ => return Err("talent selector cast damage type".into()) };
    let period = match a.opt_i64("_timeMode") {
        0 => Period::AttackTime,
        3 => {
            let v = bb(a.opt_str("_cooldownKey")).unwrap_or(a.opt_f64("_cooldown"));
            if !v.is_finite() || v < 0. { return Err("talent selector cast cooldown invalid".into()); }
            Period::Fixed(Fp::from_data(v))
        }
        m => return Err(format!("talent selector cast _timeMode {m} not hosted")),
    };
    let literal = a.opts.get("_atkScale").and_then(|v| v.as_f64()).filter(|v| v.is_finite() && *v >= 0.).ok_or("talent selector cast _atkScale missing")?;
    let key = a.opt_str("_atkScaleKey");
    let factor = if key.is_empty() { 1. } else { bb(key).ok_or_else(|| format!("talent selector cast board {key} missing"))? };
    if !factor.is_finite() || factor < 0. { return Err("talent selector cast scale invalid".into()); }
    // Selector: AdvancedSelectorWithInstanceUid (OnPostFilter ) on
    // top of AdvancedSelector. `_ignoreHitRange` is only admitted with a
    // GlobalRange, where IsTargetInHitRange removes nothing (猜想: the
    // global range has no hit-range limit in this engine either).
    let (sp, sc) = a.opts.get("_selector").and_then(|v| v["$ref"].as_str()).and_then(|r| r.rsplit_once('#')).ok_or("talent selector cast selector missing")?;
    let raw = p.at(sp).find(|c| c.class == sc).ok_or("talent selector cast selector body missing")?;
    let uid_key = match sc {
        "AdvancedSelectorWithInstanceUid" => Some(raw.opt_str("_blackboardKey").to_string()).filter(|k| !k.is_empty()),
        "AdvancedSelector" => None,
        other => return Err(format!("talent selector cast selector {other} not hosted")),
    };
    if raw.opt_i64("_ignoreHitRange") != 0 && !p.at(sp).any(|c| c.class == "GlobalRange") {
        return Err("talent selector cast _ignoreHitRange outside a GlobalRange".into());
    }
    let max_raw = if raw.opt_i64("_limitTargetNum") != 0 { bb(raw.opt_str("_maxTargetKey")).map(|v| (v as f32).floor() as i64).unwrap_or(raw.opt_i64("_maxNum")) } else { 128 };
    if max_raw < 0 { return Err("talent selector cast negative max target".into()); }
    let mut plain = p.clone();
    for c in plain.comps.iter_mut().filter(|c| c.path == sp && c.class == sc) {
        c.class = "AdvancedSelector".into();
        for k in ["_blackboardKey", "_ignoreHitRange", "_limitTargetNum"] { c.opts.remove(k); }
    }
    let mut holder = a.clone();
    holder.opts.insert("_selector".into(), serde_json::json!({"$ref": format!("{sp}#AdvancedSelector")}));
    let selector = Arc::new(crate::selector_runtime::compile_selector(&plain, &holder, bb)?);
    let mut buffs = Vec::new();
    for b in a.buffs.get("_activeBuffs").into_iter().flatten() {
        buffs.extend(crate::enemy_casting_buff::bind_literal(b, bb, true, bb_known)?);
    }
    Ok(Plan { name, path: path.to_string(), selector, uid_key, max: max_raw as usize, dtype, scale: Fp::from_data(literal).mul(Fp::from_data(factor)), period, buffs })
}

/// Runtime nodes of this Host (nodes.rs `Op::TalentSelectorCast`).
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// TriggerAbilityUseSelectorMergeBB (`_castDirectly` / `_excludeTarget`
    /// / `_checkSrcCastable` false).
    Cast { source: Role, target: Role, name: String, check_ready: bool },
    /// UpdateAbilityCoolDown `_useNewPeriod` false: ResetCooldown(wait_first).
    ResetCooldown { owner: Role, name: String, wait_first: bool },
    /// ModifyAbilityBlackboard `_useOtherAbility` + `_assignString` literal.
    AssignString { owner: Role, name: String, key: String, value: String },
}

fn flag(a: &Value, k: &str) -> Result<bool, String> {
    match &a[k] { Value::Null => Ok(false), Value::Bool(b) => Ok(*b), v => v.as_i64().map(|n| n != 0).ok_or_else(|| format!("{k} not a bool")) }
}

/// nodes.rs `covers`: the merge-bb trigger is an interpreter kind only in scope.
pub fn covers(kind: &str) -> bool { kind == "TriggerAbilityUseSelectorMergeBB" && active() }

/// nodes.rs `compile_op` prefix: Some only for the nodes this scope hosts.
pub(crate) fn compile(class: &str, a: &Value, bb: &dyn Fn(&str) -> Option<f64>, bb_str: &dyn Fn(&str) -> Option<String>) -> Option<Result<Op, String>> {
    if !active() { return None; }
    let name = || a["_abilityName"].as_str().unwrap_or("").to_string();
    let run = || -> Result<Op, String> {
        Ok(match class {
            "TriggerAbilityUseSelectorMergeBB" => {
                for k in ["_castDirectly", "_excludeTarget", "_checkSrcCastable"] {
                    if flag(a, k)? { return Err(format!("TriggerAbilityUseSelectorMergeBB {k} branch not hosted")); }
                }
                let n = name();
                if !in_scope(&n) { return Err(format!("TriggerAbilityUseSelectorMergeBB {n}: no hosted talent RangedAttack")); }
                Op::TalentSelectorCast(Box::new(Node::Cast {
                    source: crate::nodes::role(&a["_sourceType"], "TriggerAbilityUseSelectorMergeBB _sourceType")?,
                    target: crate::nodes::role(&a["_targetType"], "TriggerAbilityUseSelectorMergeBB _targetType")?,
                    name: n, check_ready: flag(a, "_checkAbilityIsReady")?,
                }))
            }
            "UpdateAbilityCoolDown" => {
                for k in ["_useNewPeriod", "_useSkillAbility", "_loadAbilityFromBlackboard"] {
                    if flag(a, k)? { return Err(format!("UpdateAbilityCoolDown {k} branch not hosted for a talent selector cast")); }
                }
                Op::TalentSelectorCast(Box::new(Node::ResetCooldown {
                    owner: crate::nodes::role(&a["_ownerType"], "UpdateAbilityCoolDown _ownerType")?,
                    name: name(), wait_first: flag(a, "_waitFirstPeriod")?,
                }))
            }
            "ModifyAbilityBlackboard" => {
                for k in ["fromAbilityBlackBoard", "_fromBuffBlackboard", "_useSnapshotAbility", "_isUpdateSelector"] {
                    if flag(a, k)? { return Err(format!("ModifyAbilityBlackboard {k} branch not hosted for a talent selector cast")); }
                }
                if !flag(a, "_useOtherAbility")? { return Err("ModifyAbilityBlackboard Buff.ability branch not hosted for a talent selector cast".into()); }
                if a["_fromBlackboardKeys"].as_str().is_some_and(|s| !s.is_empty()) { return Err("ModifyAbilityBlackboard string from blackboard not hosted".into()); }
                let key = a["_blackboardKeys"].as_str().filter(|s| !s.is_empty()).ok_or("ModifyAbilityBlackboard _blackboardKeys empty")?;
                Op::TalentSelectorCast(Box::new(Node::AssignString {
                    owner: crate::nodes::role(&a["_abilityOwnerType"], "ModifyAbilityBlackboard _abilityOwnerType")?,
                    name: name(), key: key.to_ascii_lowercase(),
                    value: a["_stringValue"].as_str().ok_or("ModifyAbilityBlackboard _stringValue missing")?.to_string(),
                }))
            }
            "AssignUidToBlackBoard" => {
                //  does not read `_buffKey`: compile the node as read.
                let mut read = a.clone();
                read["_buffKey"] = Value::String(String::new());
                return crate::nodes::compile_op(&read, bb, bb_str);
            }
            "EmitProjectile" => Op::AlwaysNext,
            _ => unreachable!(),
        })
    };
    let hosted = match class {
        "TriggerAbilityUseSelectorMergeBB" => true,
        "UpdateAbilityCoolDown" => in_scope(&name()),
        "ModifyAbilityBlackboard" => in_scope(&name()) && a["_assignString"] == true,
        "AssignUidToBlackBoard" => a["_buffKey"].as_str().is_some_and(|s| !s.is_empty()),
        "EmitProjectile" => AURA.with(|c| c.get()) && emit_presentation_only(a),
        _ => false,
    };
    hosted.then(run)
}

/// EmitProjectile whose whole payload is the AuraAbility's (null) projectile
/// actions/buffs: nothing reaches the battle state.
fn emit_presentation_only(a: &Value) -> bool {
    a["_sourceType"] == "BUFF_SOURCE"
        && a["_actions"].is_null()
        && a["_buffDataList"].as_array().is_some_and(|v| v.is_empty())
        && ["_overwriteActions", "_overwriteBuffs", "_extraBlackboard", "_useAbilityFromOther", "_useSnapshotAbilityWhenFromBuff", "_dealHitTargetAfterCreate", "_cacheAtkToActions", "_useProjectileAsTarget", "_useTileAsTarget"]
            .iter().all(|k| matches!(a[*k], Value::Null | Value::Bool(false)))
}
