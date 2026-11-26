//! A6 g9b (A5 group 9 / group 5): the ordinary UnitMode `_attack` /
//! `_combat` slot whose ability is an AnimatedActionToOwnerAbility with a
//! non-empty serialized `_actions` list (enemy_2143_shwksc /
//! enemy_2144_shwks2: one SummonEnemiesFollowMyRoute node).
//!
//! Native (spec rule-spec):
//! * AnimatedActionToOwnerAbility.OnSpellStart f40070 (token in the file
//!   header) L31-35: `AbilityStandard.OnSpellStart` 5ffc20 first (owner
//!   alive / `_ignoreIfOwnerDead`, then the owner's target check); false ->
//!   no action runs. L36-43: Context.ChangeGuard ability = this, target =
//!   source = owner. L44-47: a null `_actions` wrapper throws. L48-90:
//!   `ActionUtil.RunActions(_actions, 2, Ability.get_blackboard, snapshot)`.
//!   L93: returns true.
//! * AlwaysTrigger.Search a82240: true (no Lua patch).
//!   AlwaysTrigger.get_target a823c0: null.
//! * Enemy.AttackWrapper.SearchTarget ad3d50: `mainAttack.isReady`, then
//!   `mainTrigger.Search(false)`; a true search with no attack-family skill
//!   passing CheckTrigger sets curTarget = trigger.target (null) and
//!   curAbility = mainAttack and returns true.
//!
//! Admission is per class and serialized fields, never per unit id. A slot
//! outside the hosted profile keeps the old `Refused("AnimatedActionToOwnerAbility")`
//! text (no new refusal text for the other 11 same-class slots).
use std::collections::BTreeMap;
use std::sync::Arc;

/// Behaviour components that may share the ability's GameObject. Any other
/// class (BuffToOwner, PassiveBuffAbility, ActionToOwner...) owns its own
/// cast-event Host and keeps the slot refused here.
const SIBLINGS: [&str; 3] = ["AnimatedActionToOwnerAbility", "AlwaysTrigger", "SelectorTrigger"];

fn ability(path: &str) -> Result<crate::prefab::EnemyPrefab, String> {
    let key = path.split('/').next().filter(|k| !k.is_empty()).ok_or("owner-action slot path has no prefab")?;
    let p = crate::prefab::get().enemy(key).ok_or("owner-action slot prefab missing")?;
    crate::enemy_casting_buff::with_fields(p, key)
}

/// The hosted serialized profile of one AnimatedActionToOwnerAbility slot.
pub(crate) fn eligible(path: &str) -> Result<(), String> {
    let p = ability(path)?;
    check(&p, path)
}

fn check(p: &crate::prefab::EnemyPrefab, path: &str) -> Result<(), String> {
    let here: Vec<_> = p.at(path).collect();
    let a = here.iter().find(|c| c.class == "AnimatedActionToOwnerAbility")
        .ok_or("AnimatedActionToOwnerAbility object missing")?;
    if let Some(c) = here.iter().find(|c| !SIBLINGS.contains(&c.class.as_str())) {
        return Err(format!("AnimatedActionToOwnerAbility sibling {} Host", c.class));
    }
    // The complete serialized fields must be present (enemy_empty_animated_fields
    // / enemy_casting_fields); a sparse prefab alone is not evidence.
    for k in ["m_Enabled", "_allowNoTarget", "_selectTargetTiming", "_interuptIfTargetDead", "_timeMode", "_activeBuffs"] {
        if !a.opts.contains_key(k) { return Err(format!("AnimatedActionToOwnerAbility {k} source missing")); }
    }
    if a.opt_i64("m_Enabled") != 1 { return Err("AnimatedActionToOwnerAbility disabled".into()); }
    // `_activeBuffs` are attached by the base cast; their lifecycle Host is the
    // casting component, not this slot.
    if a.opts["_activeBuffs"].as_array().is_none_or(|b| !b.is_empty()) || a.buffs.get("_activeBuffs").is_some_and(|b| !b.is_empty()) {
        return Err("AnimatedActionToOwnerAbility _activeBuffs Host".into());
    }
    // AlwaysTrigger casts with a null target: only the allow-no-target
    // validation is hosted. Re-search / target-death interrupts are other
    // AbilityStandard branches.
    if a.opt_i64("_allowNoTarget") != 1 { return Err("AnimatedActionToOwnerAbility _allowNoTarget 0 target validation Host".into()); }
    if a.opt_i64("_selectTargetTiming") != 0 { return Err("AnimatedActionToOwnerAbility _selectTargetTiming Host".into()); }
    if a.opt_i64("_interuptIfTargetDead") != 0 { return Err("AnimatedActionToOwnerAbility _interuptIfTargetDead Host".into()); }
    // _timeMode 0: the cast length / OnAttack point come from the ordinary
    // attack_timing record (UpdatePlaybackSpeed), as for every enemy slot.
    if a.opt_i64("_timeMode") != 0 { return Err("AnimatedActionToOwnerAbility _timeMode Host".into()); }
    match a.actions.as_ref() {
        Some(serde_json::Value::Array(list)) if !list.is_empty() => Ok(()),
        _ => Err("AnimatedActionToOwnerAbility non-empty _actions source missing".into()),
    }
}

/// Per template: compile every admitted slot's `_actions` with the
/// ability's own blackboard (talent board, prefixes stripped, as the
/// casting component does). Summon keys go to the caller's
/// `take_summon_keys` window (data.rs compile_enemy).
pub(crate) fn compile(t: &crate::data::EnemyTemplate, p: &crate::prefab::EnemyPrefab) -> BTreeMap<String, Result<Arc<Vec<crate::nodes::Op>>, String>> {
    let mut out = BTreeMap::new();
    for m in crate::enemy_sm::modes_of(&t.prefab) {
        for s in [m.attack.as_ref(), m.combat_own.as_ref()].into_iter().flatten() {
            if s.kind != crate::enemy_sm::SlotKind::OwnerActionList || out.contains_key(&s.path) {
                continue;
            }
            out.insert(s.path.clone(), program(t, p, &s.path).map(Arc::new));
        }
    }
    out
}

fn program(t: &crate::data::EnemyTemplate, p: &crate::prefab::EnemyPrefab, path: &str) -> Result<Vec<crate::nodes::Op>, String> {
    check(p, path)?;
    let a = p.at(path).find(|c| c.class == "AnimatedActionToOwnerAbility").ok_or("AnimatedActionToOwnerAbility object missing")?;
    let actions = a.actions.as_ref().ok_or("AnimatedActionToOwnerAbility _actions missing")?;
    // Ability.get_blackboard: the same board the casting component binds.
    let board = crate::enemy_casting_buff::board(t, path);
    let strings = crate::enemy_casting_buff::board_strings(t, path);
    let bb = |key: &str| {
        board.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|x| x.1)
            .or_else(|| t.talent_bb.iter().find(|(k, _, _)| k.eq_ignore_ascii_case(key)).map(|x| x.1))
    };
    let st = |key: &str| strings.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|x| x.1.clone());
    let _scope = crate::component::AbilityBbStr::set(strings.clone());
    // OnSpellStart f40070 L42-43: target = source = owner (an Enemy).
    crate::nodes::with_owner_side(true, || crate::nodes::compile_tile_actions(actions, &bb, &st))
        .map_err(|why| format!("AnimatedActionToOwnerAbility _actions: {why}"))
}
