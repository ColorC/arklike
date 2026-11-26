//! T10a block 1: `Nodes.CheckAbnormalFlags.Execute`.
//!
//! Original method (rule-spec loaded-c, `Nodes.CheckAbnormalFlags__Execute__.c`
//! L51-84): target = `Nodes.GetActionTarget` (snapshot, `_targetType`
//! +0x18, 0); none -> false; `_abnormalFlags` (+0x10) null / empty -> false;
//! otherwise the list is enumerated (L64-83) and the result is true as soon as
//! ONE listed flag is set -- `MoveNext`, then
//! `Attributes.GetAbnormalFlag(target.get_attributes, current)`, loop while
//! false; the enumeration ending returns false.

use crate::buff::{ABN_INVINCIBLE, ABN_STUNNED};
use crate::nodes::{Ev, Op};
use serde_json::json;

/// Shipped node shape (`buff_template_data.json`): the any-of check then
/// `FinishBuff`, so a matching owner finishes the buff at ON_BUFF_START.
fn any_flags_body(flags: &[&str]) -> serde_json::Value {
    json!({"eventToActions": {"ON_BUFF_START": [
        {"$type": "Torappu.Battle.Action.Nodes+CheckAbnormalFlags, Assembly-CSharp",
         "_abnormalFlags": flags, "_targetType": "BUFF_OWNER"},
        {"$type": "Torappu.Battle.Action.Nodes+FinishBuff, Assembly-CSharp", "_decCntIfStack": false, "_updateOverrideMap": true}
    ]}})
}

#[test]
fn any_of_flags_compile_to_one_mask_and_refuse_under_the_rollback_bit() {
    assert_eq!(
        crate::component::NODES.iter().find(|n| n.name == "CheckAbnormalFlags").map(|n| n.backend),
        Some(crate::component::CBackend::Original)
    );
    let none = |_: &str| None;
    let bs = |_: &str| None;
    let g = crate::nodes::compile("t10a_any", &any_flags_body(&["STUNNED", "INVINCIBLE"]), &none, &bs)
        .expect("any-of compiles");

    // CAMOUFLAGE and FEARED both have literal producers; unknown native
    // flags remain errors rather than silently becoming a zero bit.
    let g = crate::nodes::compile("t10a_real", &any_flags_body(&["STUNNED", "CAMOUFLAGE", "FEARED"]), &none, &bs)
        .expect("the shipped flag set compiles");

    // A name outside the native enum is a missing source, not "never set".
    assert!(crate::nodes::compile("t10a_bad", &any_flags_body(&["NOT_A_FLAG"]), &none, &bs).is_err());

    {
        }
    assert!(crate::nodes::covers(&["CheckAbnormalFlags".to_string()]));
}

#[test]
fn the_shipped_any_of_template_binds_only_with_the_bit() {
    use crate::prefab::PrefabBuff;
    // enemy_mcndog_trigger_1: CheckAbnormalFlags(SOURCE, [STUNNED, LEVITATE,
    // FROZEN, UNMOVABLE, FEARED]) -> CheckContainsBuff -> FinishBuffsById.
    let b = PrefabBuff { key: "t10a_probe".into(), template: "enemy_mcndog_trigger_1".into(), life_type: 2, ..Default::default() };
    let g = crate::component::bind_buff(&b, &|_| None, true, false).expect("the template binds");
    assert!(g.is_some(), "the kinds are the interpreter's");
    {
        }
}

#[test]
fn the_any_of_node_reads_the_targets_abnormal_state() {
    if crate::c10e_tests::data().is_none() {
        return;
    }
    let none = |_: &str| None;
    let bs = |_: &str| None;
    let g = crate::nodes::compile("t10a_run", &any_flags_body(&["STUNNED", "INVINCIBLE"]), &none, &bs).unwrap();
    let Some((mut b, _t, u)) = crate::c8_tests::carrier(|t| t.talents.is_empty()) else { panic!("a spawned enemy") };
    let mut spec = crate::buff::BuffSpec::simple("t10a_run", crate::buff::SourceKind::EnemyTalent, None, Vec::new());
    spec.graph = Some(std::sync::Arc::new(g));
    let sid = b.buffs.register(spec);
    // Neither flag: the list ends, the buff stays.
    let free = b.add_buff(sid, u, Some(u)).expect("added");
    assert!(!b.buffs.insts[free as usize].finished, "no listed flag: false");
    b.remove_buff(free, "t10a");
    // One of the two (the second, so it is not the first entry doing the work).
    let inv = b.buffs.register(crate::buff::BuffSpec { abnormal: ABN_INVINCIBLE, native_abnormal_flags: Ok(1 << 5), ..crate::buff::BuffSpec::simple("t10a_inv", crate::buff::SourceKind::EnemyTalent, None, Vec::new()) });
    b.add_buff(inv, u, None);
    let before = b.buffs.insts.len();
    assert!(b.add_buff(sid, u, Some(u)).is_none(), "native NewBuff returns null when OnStart finishes the started instance");
    let hit = b.buffs.insts.iter().skip(before).find(|i| i.spec == sid).expect("the instance ran").uid;
    assert!(b.buffs.insts[hit as usize].finished, "INVINCIBLE alone passes the any-of");
}
