//! A6 g5b: the ordinary UnitMode `_combat` slot whose ability is an
//! InstantActionToOwnerAbility (enemy_10037_cnvpcar / enemy_10037_cnvpcar_2:
//! one InstantKill node on SOURCE).
//!
//! Native (spec rule-spec, class InstantActionToOwnerAbility: EmptyAbility):
//! * OnSpellStart f4d990 (token ): owner != null -> Context.ChangeGuard
//!   ability = this, target = source = owner; a null `_actions` wrapper throws;
//!   `ActionUtil.RunActions(_actions, 2, Ability.get_blackboard)`; returns true.
//!   A null owner finishes the ability (vfunc 2) and returns false. It does
//!   NOT call AbilityStandard.OnSpellStart (unlike AnimatedActionToOwnerAbility
//!   f40070).
//! * get_allowNoTarget f4dc90 = true, get_alwaysIncludeTarget f4dcf0 = false,
//!   get_selectTargetSource f4ddb0 = 1, get_category f4dd50 = 4.
//! * EmptyAbility: get_cooldown 60a6c0 = FP(0); get_ignorePalsyInterrupt
//!   60a740 = true; OnWaitForPreDelay 60a390 / OnWaitForPostDelay 60a300 return
//!   iterators whose MoveNext (611140 / 611060) yield one object once.
//! * AbilityStandard.<_DoCast>d__86.MoveNext 6113b0: state 0 OnEvent(2), yield
//!   the pre-delay; state 1 -> (target source / timing checks) -> OnSpellStart
//!   (klass[4]+0x130; false ends the coroutine) -> ExecuteSpell
//!   (klass[5]+0x80) -> OnEvent(5) -> owner alive (or `_ignoreIfOwnerDead`)
//!   -> yield the post-delay, else finish(2).
//!
//! The slot therefore takes one coroutine step from the cast start to the
//! spell and one more to the finish: the existing zero-length-clip coroutine
//! host (`ZeroClipWait::Pre` / `Post`, `queue_native_coroutine`), with no
//! animation, no facing and no damage packet.
//!
//! Admission is per class and serialized fields, never per unit id. The
//! complete fields come from `data/enemy_instant_owner_action_fields.json`
//! (scripts/m1_extract_enemy_instant_owner_action_slot.py, bindings
//! enemies.json); the sparse prefab alone is not evidence. A slot outside the
//! hosted profile keeps the old `Refused("InstantActionToOwnerAbility")` text.
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) const CLASS: &str = "InstantActionToOwnerAbility";

#[derive(serde::Deserialize)]
struct Row {
    component_index: usize,
    path: String,
    class: String,
    opts: serde_json::Map<String, serde_json::Value>,
    actions: Option<serde_json::Value>,
}

#[derive(serde::Deserialize)]
struct File {
    enemies: BTreeMap<String, Vec<Row>>,
}

fn file() -> &'static File {
    static F: std::sync::OnceLock<File> = std::sync::OnceLock::new();
    F.get_or_init(|| serde_json::from_str(crate::rule_data_str!("enemy_instant_owner_action_fields.json"))
        .expect("instant owner action fields"))
}

/// The serialized row of the slot's component, checked against the prefab's
/// component identity (index, path, class).
fn row(path: &str) -> Result<&'static Row, String> {
    let key = path.split('/').next().filter(|k| !k.is_empty()).ok_or("instant owner-action slot path has no prefab")?;
    let p = crate::prefab::get().enemy(key).ok_or("instant owner-action slot prefab missing")?;
    let r = file().enemies.get(key).and_then(|rows| rows.iter().find(|r| r.path == path && r.class == CLASS))
        .ok_or("InstantActionToOwnerAbility serialized fields source missing")?;
    let c = p.comps.get(r.component_index).ok_or("InstantActionToOwnerAbility component identity missing")?;
    if c.path != r.path || c.class != r.class {
        return Err("InstantActionToOwnerAbility component identity mismatch".into());
    }
    // Any other behaviour on the same GameObject (BuffToOwner, casting
    // components...) owns its own cast-event Host: not hosted here.
    if let Some(o) = p.at(path).find(|c| c.class != CLASS) {
        return Err(format!("InstantActionToOwnerAbility sibling {} Host", o.class));
    }
    Ok(r)
}

/// The hosted serialized profile of one InstantActionToOwnerAbility slot.
pub(crate) fn eligible(path: &str) -> Result<(), String> {
    let r = row(path)?;
    for k in ["m_Enabled", "_selector", "_ignoreIfOwnerDead"] {
        if !r.opts.contains_key(k) { return Err(format!("InstantActionToOwnerAbility {k} source missing")); }
    }
    if r.opts["m_Enabled"].as_i64() != Some(1) { return Err("InstantActionToOwnerAbility disabled".into()); }
    // get_selectTargetSource f4ddb0 = 1: UpdateTargets 600720 asks `_selector`
    // only when it is non-null. A real selector would fill m_castTargets
    // (not read by OnSpellStart, but by the selector's OnCastedOnTarget):
    // that branch is not hosted.
    if !r.opts["_selector"].is_null() { return Err("InstantActionToOwnerAbility _selector Host".into()); }
    // _DoCast 6113b0 post-spell branch: the owner-dead / `_ignoreIfOwnerDead`
    // choice between the post-delay and finish(2) is the only one hosted.
    if r.opts["_ignoreIfOwnerDead"].as_i64() != Some(0) { return Err("InstantActionToOwnerAbility _ignoreIfOwnerDead Host".into()); }
    match r.actions.as_ref() {
        Some(serde_json::Value::Array(list)) if !list.is_empty() => Ok(()),
        _ => Err("InstantActionToOwnerAbility non-empty _actions source missing".into()),
    }
}

/// Per template: compile every admitted slot's `_actions` with the ability's
/// own blackboard (the same binding as enemy_owner_action_slot).
pub(crate) fn compile(t: &crate::data::EnemyTemplate) -> BTreeMap<String, Result<Arc<Vec<crate::nodes::Op>>, String>> {
    let mut out = BTreeMap::new();
    for m in crate::enemy_sm::modes_of(&t.prefab) {
        for s in [m.attack.as_ref(), m.combat_own.as_ref()].into_iter().flatten() {
            if s.kind != crate::enemy_sm::SlotKind::InstantOwnerActions || out.contains_key(&s.path) {
                continue;
            }
            out.insert(s.path.clone(), program(t, &s.path).map(Arc::new));
        }
    }
    out
}

fn program(t: &crate::data::EnemyTemplate, path: &str) -> Result<Vec<crate::nodes::Op>, String> {
    eligible(path)?;
    let actions = row(path)?.actions.as_ref().ok_or("InstantActionToOwnerAbility _actions missing")?;
    // Ability.get_blackboard: the board the casting component binds.
    let board = crate::enemy_casting_buff::board(t, path);
    let strings = crate::enemy_casting_buff::board_strings(t, path);
    let bb = |key: &str| {
        board.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|x| x.1)
            .or_else(|| t.talent_bb.iter().find(|(k, _, _)| k.eq_ignore_ascii_case(key)).map(|x| x.1))
    };
    let st = |key: &str| strings.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|x| x.1.clone());
    let _scope = crate::component::AbilityBbStr::set(strings.clone());
    // OnSpellStart f4d990: target = source = owner (an Enemy).
    crate::nodes::with_owner_side(true, || crate::nodes::compile_tile_actions(actions, &bb, &st))
        .map_err(|why| format!("InstantActionToOwnerAbility _actions: {why}"))
}

/// The synthetic slot timing of an EmptyAbility: no animation clip, the
/// pre-delay and post-delay each one yielded coroutine step (611140 / 611060).
/// Carried by the zero-length-clip coroutine host of the state machine.
pub(crate) fn timing() -> crate::attack_timing::Timing {
    crate::attack_timing::Timing {
        clip: Some(crate::fp::Fp::ZERO),
        hit: None,
        wait_event: false,
        max_anim_scale: crate::fp::Fp::from_int(-1),
        escape: crate::fp::Fp::ZERO,
        reselect: false,
        three: None,
        nopre: None,
        spells: [crate::fp::Fp::ZERO; crate::attack_timing::MAX_SPELLS],
        n_spells: 0,
    }
}
