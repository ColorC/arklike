//! A6 g9j: ro5_t_8 `token_10053_radian_tower3` (453-level gate, 4 refusals
//! `alias "token_10053_radian_tower3#N": unsupported creation dependency:
//! .../Talents/1/LinkAura:AuraAbility (template token_radian_tower3_t[link_buff]:
//! event ON_BUFF_TRIGGER);.../Talents/1/PrismAttack:RangedAttack (RangedAttack)`).
//! * TriggerAbilityUseSelectorMergeBB.Execute,
//!   AdvancedSelectorWithInstanceUid.OnPostFilter,
//!   UpdateAbilityCoolDown.Execute, ModifyAbilityBlackboard.Execute
//!   , AssignUidToBlackBoard.Execute, EmitProjectile.Execute
//!    + AuraAbility.GetProjectileActions (talent_selector_cast.rs).
//! * AbilityParallelGroup normal attack [LinkBuff AnimatedActionToTargetAbility,
//!   Attack RangedAttack] (predefined_combat.rs group_plan).
use crate::{battle::Battle, component::CKind, event::NullSink, fp::Fp, world::Uid};
type B = Battle<NullSink>;

const TOWER: &str = "token_10053_radian_tower3";
const LINK_BUFF: &str = "token_radian_tower3_t[link_buff]";

fn level() -> Option<B> { level_with(&[]) }

// `hidden` = server-decided hiddenGroup keys that are on. ro5_t_8 activates
// towers #1/#2/#4/#5 unconditionally (none inside another's 3-1 range); the
// other eight (#3, #6..#12) are `hiddenGroup: "fstar"`, and only with them do
// towers face each other (e.g. #1 (7,3) LEFT covers #7 (6,2)).
fn level_with(hidden: &[&str]) -> Option<B> {
    let data = crate::c10e_tests::data()?;
    let mut s = crate::c10e_tests::snap("rogue_5", "ro5_t_8", &serde_json::json!("Obt/Roguelike/RO5/level_rogue5_t-8"));
    s.hidden_groups = hidden.iter().map(|g| g.to_string()).collect();
    Some(Battle::new(data, &s, NullSink, false).unwrap())
}

fn prefab() -> Option<crate::prefab::EnemyPrefab> {
    let raw = crate::predefined_assets::doc()["entities"].get(TOWER)?;
    Some(crate::predefined_assets::prefab(raw))
}

fn tower_refusals(b: &B) -> Vec<String> {
    let mut out: Vec<String> = b.refused.iter().map(|(_, d)| d.clone()).filter(|d| d.contains(TOWER) || d.contains("radian")).collect();
    out.extend(b.level.predefined.iter().filter(|p| p.key == TOWER).filter_map(|p| p.creation_refusal.clone().map(|e| format!("{}: {e}", p.alias))));
    out
}

fn towers(b: &B) -> Vec<Uid> {
    (0..b.world.len()).filter(|&u| b.world.alive[u] && b.world.op[u].as_ref().is_some_and(|o| b.ops[o.template as usize].char_id == TOWER)).map(|u| u as Uid).collect()
}

fn holds(b: &B, u: Uid, key: &str) -> Vec<(crate::buff::BuffUid, Option<Uid>)> {
    b.buffs.by_owner.get(u as usize).into_iter().flatten().copied()
        .filter(|&x| !b.buffs.insts[x as usize].finished && b.buffs.specs[b.buffs.insts[x as usize].spec as usize].key == key)
        .map(|x| (x, b.buffs.insts[x as usize].source)).collect()
}

#[test]
// The merge-bb trigger is an interpreter kind only inside the scope a
// prefab with a talent selector cast opens; every other template keeps its
// previous route (and refusal text).
fn merge_bb_trigger_is_hosted_only_in_the_prefab_scope() {
    let Some(p) = prefab() else { return };
    let kinds = vec!["TriggerAbilityUseSelectorMergeBB".to_string(), "TriggerBuffsByKeys".to_string()];
    assert!(!crate::nodes::covers(&kinds), "outside any scope the kind stays uncovered");
    let names = crate::talent_selector_cast::scan(&p);
    assert_eq!(names, vec!["PrismAttack".to_string()], "only the talent RangedAttack named by link_buff");
    {
        let _scope = crate::talent_selector_cast::Scope::enter(names);
        assert!(crate::nodes::covers(&kinds));
    }
    assert!(!crate::nodes::covers(&kinds), "scope restored on drop");
}

#[test]
// Normal attack: AbilityParallelGroup [LinkBuff AnimatedActionToTargetAbility
// (_activeBuffs trigger_link), Attack RangedAttack (magical, atk_scale,
// _activeBuffs normal_aoe)] behind the BlockedOrAdvancedSelector trigger;
// keyed by the mode path so the creation guard sees the mode hosted.
fn group_normal_attack_compiles_link_then_packet() {
    let Some(p) = prefab() else { return };
    // Production order (predefined.rs): the scope is open before the attack
    // plans bind trigger_link (AssignUidToBlackBoard with `_buffKey`).
    let _scope = crate::talent_selector_cast::Scope::enter(crate::talent_selector_cast::scan(&p));
    let plans = crate::predefined_combat::compile_with_skill(&p, &[], &[], 1).expect("plans");
    let d = plans.iter().find(|x| x.path == format!("{TOWER}/Modes/Default")).expect("Default mode hosted");
    assert_eq!(d.mode, 0);
    assert!(d.attack_state);
    assert_eq!(d.dtype, crate::data::DamageType::Magical);
    assert_eq!(d.scale, Fp::ONE);
    assert!(d.cooldown.is_none(), "_timeMode 0: the owner's attack interval");
    assert_eq!(d.pre_buffs.iter().map(|b| b.0.key.clone()).collect::<Vec<_>>(), vec!["token_radian_tower3_s_3[trigger_link]".to_string()]);
    assert_eq!(d.buffs.iter().map(|b| b.0.key.clone()).collect::<Vec<_>>(), vec!["token_radian_tower3_s_3[normal_aoe]".to_string()]);
    assert_eq!(d.selector.max, 1);
}

#[test]
// Creation: no radian refusal at load; the template carries the LinkAura
// (link_buff with an ON_BUFF_TRIGGER graph) and the PrismAttack selector
// cast (instance-uid key atk_target_uid, max 1, magical, prism_aoe).
fn ro5_t_8_towers_compile_link_aura_and_prism_cast() {
    let Some(b) = level() else { return };
    let r = tower_refusals(&b);
    assert!(r.is_empty(), "{r:?}");
    let t = b.ops.iter().position(|o| o.char_id == TOWER).expect("tower template");
    let talents = &b.ops[t].comp_talents;
    let prism = talents.iter().find_map(|a| match &a.kind { CKind::SelectorCast { plan } if a.path.contains("/Modes/Default/") => Some(plan.clone()), _ => None }).expect("Default PrismAttack");
    assert_eq!(prism.name, "PrismAttack");
    assert_eq!(prism.uid_key.as_deref(), Some("atk_target_uid"));
    assert_eq!(prism.max, 1);
    assert_eq!(prism.dtype, crate::data::DamageType::Magical);
    assert_eq!(prism.period, crate::talent_selector_cast::Period::AttackTime);
    assert_eq!(prism.buffs.iter().map(|b| b.key.clone()).collect::<Vec<_>>(), vec!["token_radian_tower3_s_3[prism_aoe]".to_string()]);
    let aura = talents.iter().find(|a| a.path.contains("/Modes/Default/") && matches!(a.kind, CKind::Aura { .. })).expect("Default LinkAura");
    let link = aura.kind.buffs().iter().find(|x| x.key == LINK_BUFF).expect("link_buff");
    assert!(link.graph.as_ref().is_some_and(|g| g.ops(crate::nodes::Ev::BuffTrigger).is_some()), "ON_BUFF_TRIGGER graph");
}

#[test]
// Level run: the activated towers are created, link to each other through
// LinkAura, attack, and a prism relay casts at the attacker's target.
fn ro5_t_8_towers_link_attack_and_relay() {
    let Some(mut b) = level_with(&["fstar"]) else { return };
    let mut linked = false;
    let mut attacked = false;
    let mut relayed = false;
    let mut reset = false;
    for _ in 0..30 * 600 {
        b.tick();
        let ts = towers(&b);
        linked |= ts.iter().any(|&u| holds(&b, u, LINK_BUFF).iter().any(|(_, s)| s.is_some_and(|s| s != u && ts.contains(&s))));
        attacked |= ts.iter().any(|&u| b.world.op_state[u as usize] == crate::systems::combat::OP_ATTACK);
        relayed |= b.talent_selector_casts.state.values().any(|s| s.affecting_until > Fp::ZERO);
        reset |= ts.iter().any(|&u| b.talent_selector_cast_string(u, "PrismAttack", "atk_target_uid").as_deref() == Some("-1"));
        if b.outcome.is_some() { break; }
        if linked && attacked && relayed && reset { break; }
    }
    let r = tower_refusals(&b);
    let all: Vec<String> = b.refused.iter().map(|(_, d)| d.clone()).collect();
    eprintln!("ro5_t_8 remaining refusals: {all:?}");
    assert!(r.is_empty(), "{r:?}");
    assert!(!towers(&b).is_empty() || linked, "towers created");
    assert!(linked, "LinkAura gives link_buff to another tower");
    assert!(attacked, "a tower enters Character ATTACK");
    assert!(relayed, "a linked tower's PrismAttack is cast by the merge-bb trigger");
    assert!(reset, "ModifyAbilityBlackboard writes atk_target_uid -1 after the relay");
}
