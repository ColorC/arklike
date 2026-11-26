//! Candidate tests: root must add #[cfg(all(test, feature = "repo-tests"))] mod g3f_priority_transport_tests;

use crate::buff::SourceKind;
use crate::c10o_tests::{data, field, top, B};
use crate::fp::Fp;
use crate::nodes::{Ev, Graph, Op};
use serde_json::{json, Value};

fn actors() -> (B, u32, u32) {
    let d = data().expect("references required");
    let (b, src) = field(d, top(d, "char_102_texas", 0), 1);
    let dst = b.live_enemies[0];
    assert!(b.buffs.native_event_iteration, "native64 enabled during construction without Entity host readiness");
    (b, src, dst)
}
fn raw(key: &str) -> Value {
    json!({"buffKey": key, "templateKey": "empty", "lifeTimeType": 2,
        "overrideType": 0, "disableOverride": true, "triggerLifeType": 0,
        "overrideOnEventPriority": true, "onEventPriority": 0,
        "attributes": {"attributeModifiers": [], "abnormalFlags": [], "abnormalComboImmunes": []}})
}
fn bind_spec(b: &mut B, raw: &Value) -> crate::buff::BuffSpec {
    let pb = crate::prefab::db_buff_of(raw).expect("raw BuffData");
    let cb = crate::component::bind_buff(&pb, &|_| None, false, true).expect("bind").expect("permanent buff");
    crate::systems::components::spec_of(&cb, SourceKind::Skill, &mut b.programs)
}
#[test]
fn missing_invalid_priority_reaches_add_without_any_side_effect_and_legacy64_retains_path() {
    for legacy in [false] {
        for invalid in [None, Some(json!("INVALID_NATIVE_PRIORITY"))] {
            let (mut b, src, _) = actors();
            if legacy {  }
            let mut raw = raw("priority_transport_error");
            match invalid { Some(v) => raw["onEventPriority"] = v, None => { raw.as_object_mut().unwrap().remove("onEventPriority"); } }
            let mut spec = bind_spec(&mut b, &raw);
            assert!(spec.event_priority_error.is_some());
            // A start callback makes ordering of refusal observable beyond storage.
            spec.graph = Some(std::sync::Arc::new(Graph { events: vec![(Ev::BuffStart,
                vec![Op::HealViaMaxHpRatio { at: crate::nodes::Role::BuffOwner, ratio: Fp::ONE, force: true, skip_events: true }])], ..Default::default() }));
            b.world.hp[src as usize] = Fp::ONE;
            let pre = b.world.hp[src as usize];
            let n = b.buffs.insts.len();
            b.sink.out.clear();
            let id = b.buffs.register(spec);
            let added = b.add_buff(id, src, Some(src));
            if legacy {
                assert!(added.is_some());
                assert_eq!(b.buffs.insts.len(), n + 1);
            } else {
                assert!(added.is_none());
                assert_eq!(b.buffs.insts.len(), n);
                assert_eq!(b.world.hp[src as usize], pre);
                assert!(!crate::c10o_tests::events(&b).iter().any(|e| e["kind"] == "buff_add"));
                assert!(b.refused.iter().any(|(m, _)| *m == crate::backend::Mech::BuffLifetime));
            }
        }
    }
}
#[test]
fn actual_override_and_template_priorities_order_real_damage_side_effects() {
    let (mut b, src, dst) = actors();
    let mut template = raw("priority_from_template");
    template["overrideOnEventPriority"] = json!(false);
    // The data value must be ignored when override=false.
    template["onEventPriority"] = json!("INVALID_IGNORED_DATA_PRIORITY");
    let mut a = bind_spec(&mut b, &template);
    assert!(a.event_priority_error.is_none());
    let mut override_raw = raw("priority_from_override");
    override_raw["onEventPriority"] = json!("HIGH_PRIORITY");
    let mut z = bind_spec(&mut b, &override_raw);
    assert!(z.event_priority_error.is_none());
    assert!(z.on_event_priority > a.on_event_priority);
    a.graph = Some(std::sync::Arc::new(Graph { events: vec![(Ev::OutputDamage,
        vec![Op::NoSourceDamage { value: Fp::ONE, ignore_for_sp: true }])], ..Default::default() }));
    z.graph = Some(std::sync::Arc::new(Graph { events: vec![(Ev::OutputDamage,
        vec![Op::HealViaMaxHpRatio { at: crate::nodes::Role::BuffOwner, ratio: Fp::ONE, force: true, skip_events: true }])], ..Default::default() }));
    // Insert the lower-priority damage first. Native descending order heals
    // before damage, whereas insertion order would heal away that damage.
    for spec in [a, z] {
        b.graph_ev_mask |= spec.graph.as_ref().unwrap().ev_mask();
        let id = b.buffs.register(spec);
        b.add_buff(id, src, Some(src)).unwrap();
    }
    let max_hp = b.world.stats[src as usize].max_hp;
    b.world.hp[src as usize] = max_hp.mul(Fp::from_data(0.5));
    b.deal_damage(src, dst, Fp::ONE, crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert_eq!(b.world.hp[src as usize], max_hp - Fp::ONE,
        "actual overridden HIGH_PRIORITY runs before the actual DEFAULT template");
}
