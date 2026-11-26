//! A6 g5b: the ordinary UnitMode `_attack` / `_combat` slot whose ability is
//! a RangedHeal (enemy_2039_syskad mode 0 Default: `projectile_enemy_syskad_1`,
//! AdvancedSelector side 1 / postFilter 3 / max `max_target` or 3).
//!
//! Native (spec rule-spec; RangedHeal: Heal: AbstractAnimatedAbility):
//! * Heal.DoSetData f5e700: m_healScale = blackboard GetFloatOrDefault
//!   ("heal_scale", 1.0); m_actions = [NewHealNode(healScale)] unless
//!   `_hasNoActionNode`; the EP branch only with `_applyEPHeal`.
//! * RangedHeal.NewHealNode f6bdc0: `_useCachedAtkOnly` 0 -> Heal.NewHealNode
//!   f5ed80 -> ApplyHeal(healScale, `_isCont`, `_isHpRatio`, `_ignoreHealFree`).
//! * RangedHeal.GetEventActions f6bc80 = null (no heal at spell event 4);
//!   GetProjectileActions f6bcf0: event 0 (projectile hit) -> m_actions.
//! * RangedHeal.OnCastOnTarget f6bfa0: AbilityStandard.OnCastOnTarget(target,
//!   actions, null, null) then BattleController.CreateProjectile(
//!   GetProjectileKey, source = owner, start = owner mount point, target hit
//!   mount point, ability).
//! * ApplyHeal.PreprocessForProjectile 11571d0: caches source.atk at launch
//!   (-1 without a source). ApplyHeal.Execute 1156e10: heal =
//!   BattleFormula.CalculateHeal(source, target, scale) (the cache when the
//!   source is null; a negative cache fails) -> Modifier.NewHeal ->
//!   target.ApplyModifier(`_ignoreHealFree`).
//! * BattleFormula.CalculateHeal 686810: AttackInfo{damageType 4 (heal),
//!   atk = source.atk, atkScale = healScale} -> CalculateDamageNoEvent.
//! * AbilityStandard.CastToTarget 5fbe40: `_selectTargetTiming` 0 / 2 ->
//!   UpdateTargets 600720 (slot 89); false -> the ability is not cast.
//!   UpdateTargets: `_selectTargetSource` 1 -> `_selector.FindTargets(owner)`
//!   into m_castTargets; `_alwaysIncludeTarget`; count > 0 unless allowNoTarget.
//! * AbilityStandard.<_DoCast>d__86.MoveNext 6113b0: only
//!   `_selectTargetTiming` 1 (slot 69) re-runs UpdateTargets(true) after the
//!   pre-delay; timing 0 keeps the cast-start m_castTargets.
//! * AbilityStandard.ExecuteSpell 5fd3d0: OnEvent(4); DoCastOnTargets 5fc6a0
//!   (slot 88: OnCastOnTarget per valid cast target); m_isDmgOrHealAbility ->
//!   OnOutputAttackOrHealEachSpell / OnOutputAttackOrHeal.
//!
//! Admission is per class and serialized fields (the complete fields of
//! `enemy_casting_buff::with_fields`), never per unit id. A slot outside the
//! hosted profile keeps the old `Refused("RangedHeal")` text.
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::fp::Fp;

pub const CLASS: &str = "RangedHeal";

/// One cast's m_castTargets (UpdateTargets at CastToTarget), carried from the
/// cast start to the spell inside the Copy state-machine records.
pub const MAX_CAST_TARGETS: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CastTargets {
    pub n: u8,
    pub ids: [crate::world::Uid; MAX_CAST_TARGETS],
}

impl CastTargets {
    pub fn from_slice(v: &[crate::world::Uid]) -> Option<Self> {
        if v.len() > MAX_CAST_TARGETS { return None; }
        let mut out = CastTargets::default();
        out.ids[..v.len()].copy_from_slice(v);
        out.n = v.len() as u8;
        Some(out)
    }
    pub fn as_slice(&self) -> &[crate::world::Uid] { &self.ids[..usize::from(self.n)] }
}

/// The compiled RangedHeal of one slot path.
#[derive(Clone, Debug)]
pub struct Plan {
    /// The ability's own `_selector` (TargetSelector.FindTargets(owner)).
    pub selector: Arc<crate::selector_runtime::SelectorSpec>,
    /// Heal.DoSetData f5e700: blackboard `heal_scale`, default 1.
    pub heal_scale: Fp,
    /// `_projectileKey` (RangedHeal.OnCastOnTarget f6bfa0 CreateProjectile).
    pub projectile: String,
}

fn ability(path: &str) -> Result<crate::prefab::EnemyPrefab, String> {
    let key = path.split('/').next().filter(|k| !k.is_empty()).ok_or("RangedHeal slot path has no prefab")?;
    let p = crate::prefab::get().enemy(key).ok_or("RangedHeal slot prefab missing")?;
    crate::enemy_casting_buff::with_fields(p, key)
}

/// The hosted serialized profile of one RangedHeal slot.
pub(crate) fn eligible(path: &str) -> Result<(), String> {
    let p = ability(path)?;
    check(&p, path)
}

/// (field, the only hosted value). Every other value is another native
/// branch of the same class and keeps the slot refused.
const PROFILE: [(&str, i64); 15] = [
    ("m_Enabled", 1),
    // CastToTarget 5fbe40 / UpdateTargets 600720: selector source, cast-start
    // selection, no forced input target, no empty cast.
    ("_selectTargetSource", 1),
    ("_selectTargetTiming", 0),
    ("_alwaysIncludeTarget", 0),
    ("_allowNoTarget", 0),
    ("_interuptIfTargetDead", 0),
    // _timeMode 0: cast length / OnAttack from the ordinary attack_timing record.
    ("_timeMode", 0),
    // Heal.DoSetData f5e700 / NewHealNode f5ed80 branches.
    ("_hasNoActionNode", 0),
    ("_isCont", 0),
    ("_isHpRatio", 0),
    ("_ignoreHealFree", 0),
    ("_applyEPHeal", 0),
    ("_applyHealScaleToEPHealScale", 0),
    // RangedHeal.NewHealNode f6bdc0: the live-atk ApplyHeal.
    ("_useCachedAtkOnly", 0),
    ("_forceAsDmgOrHealAbility", 0),
];

fn check(p: &crate::prefab::EnemyPrefab, path: &str) -> Result<(), String> {
    let here: Vec<_> = p.at(path).collect();
    let a = here.iter().find(|c| c.class == CLASS).ok_or("RangedHeal object missing")?;
    // Behaviour components on the ability's GameObject own cast-event Hosts
    // (BuffToOwner, casting components...): not hosted here.
    if let Some(c) = here.iter().find(|c| c.class != CLASS) {
        return Err(format!("RangedHeal sibling {} Host", c.class));
    }
    for (k, v) in PROFILE {
        if !a.opts.contains_key(k) { return Err(format!("RangedHeal {k} source missing")); }
        if a.opt_i64(k) != v { return Err(format!("RangedHeal {k} {} Host", a.opt_i64(k))); }
    }
    if a.opts.get("_activeBuffs").and_then(|v| v.as_array()).is_none_or(|b| !b.is_empty())
        || a.buffs.get("_activeBuffs").is_some_and(|b| !b.is_empty()) {
        return Err("RangedHeal _activeBuffs Host".into());
    }
    if a.opts.get("_selector").and_then(|v| v.get("$ref")).and_then(|v| v.as_str()).is_none() {
        return Err("RangedHeal _selector source missing".into());
    }
    match a.opts.get("_projectileKey").and_then(|v| v.as_str()) {
        Some(k) if !k.is_empty() => Ok(()),
        _ => Err("RangedHeal _projectileKey source missing".into()),
    }
}

/// Per template: the admitted RangedHeal slots of every mode, bound with that
/// mode's attack blackboard (Talent.GenerateAttackBlackboard `attack@` keys).
/// Returns the plans and the talent blackboard keys they consumed.
pub(crate) fn compile(t: &crate::data::EnemyTemplate, p: &crate::prefab::EnemyPrefab)
    -> (BTreeMap<String, Result<Arc<Plan>, String>>, Vec<String>) {
    let mut out: BTreeMap<String, Result<Arc<Plan>, String>> = BTreeMap::new();
    let mut owner: BTreeMap<String, usize> = BTreeMap::new();
    let mut keys = Vec::new();
    for (mode, m) in crate::enemy_sm::modes_of(&t.prefab).iter().enumerate() {
        for s in [m.attack.as_ref(), m.combat_own.as_ref()].into_iter().flatten() {
            if s.kind != crate::enemy_sm::SlotKind::RangedHeal { continue; }
            match owner.get(&s.path) {
                Some(&first) if first == mode => continue,
                // One Ability object serves one mode's blackboard here.
                Some(_) => { out.insert(s.path.clone(), Err("RangedHeal Ability shared by several modes' blackboards".into())); continue; }
                None => { owner.insert(s.path.clone(), mode); }
            }
            out.insert(s.path.clone(), plan(t, p, mode, &s.path, &mut keys).map(Arc::new));
        }
    }
    (out, keys)
}

fn plan(t: &crate::data::EnemyTemplate, p: &crate::prefab::EnemyPrefab, mode: usize, path: &str, keys: &mut Vec<String>) -> Result<Plan, String> {
    check(p, path)?;
    let a = p.at(path).find(|c| c.class == CLASS).ok_or("RangedHeal object missing")?;
    let used = std::cell::RefCell::new(Vec::new());
    let bb = |key: &str| {
        let row = crate::enemy_attack_multitarget_mode_payload_hosts::projected(t, p, mode, key)?;
        used.borrow_mut().push(row.0.clone());
        Some(row.1)
    };
    let selector = crate::selector_runtime::compile_selector(p, a, &bb).map_err(|why| format!("RangedHeal _selector: {why}"))?;
    if selector.max > MAX_CAST_TARGETS {
        return Err(format!("RangedHeal target limit {} above the hosted cast list", selector.max));
    }
    let heal_scale = Fp::from_data(bb("heal_scale").unwrap_or(1.0));
    let projectile = a.opt_str("_projectileKey").to_string();
    // A projectile without a positive speed has no flight Host.
    crate::prefab::get().projectiles.get(&projectile).and_then(|x| x.speed).filter(|v| *v > 0.0)
        .ok_or_else(|| format!("RangedHeal projectile {projectile} speed source missing"))?;
    keys.extend(used.into_inner());
    Ok(Plan { selector: Arc::new(selector), heal_scale, projectile })
}
