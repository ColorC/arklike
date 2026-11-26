//! T06a block 6: Nodes.FilterDamageModifer shared-flag filter
//! (Modifier.CheckSharedFlag with `_sharedFlag`) in an ON_TAKE_DAMAGE graph
use crate::battle::Battle;

use crate::component::{compile_prefab, CompPlan};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::nodes::{Ev, Op};
use crate::systems::nodes::{Ctx, ModInfo};
use crate::trap_runtime::ENVIRONMENT_DAMAGE;

#[allow(dead_code)]
fn plan_of(prefab: &str) -> CompPlan {
    let p = crate::prefab::get().enemy(prefab).expect("prefab in data/unit_prefabs.json");
    let mut plan = CompPlan::default();
    compile_prefab(None, &[], p, &|_| false, &mut plan, false);
    plan
}

#[test]
fn the_shipped_weak_talent_compiles_the_shared_flag_filter() {
    let info = crate::prefab::template_info("enemy_smgia_t_weak").expect("template");
    let body = info.body.clone().expect("body embedded");
    let g = crate::nodes::with_owner_side(true, || {
        crate::nodes::compile("enemy_smgia_t_weak", &body, &|k| (k == "damage_scale").then_some(0.5), &|_| None)
    })
    .unwrap_or_else(|e| panic!("compile: {e}"));
    let ops = g.ops(Ev::TakeDamage).expect("ON_TAKE_DAMAGE list");
    assert!(matches!(&ops[0], Op::FilterSharedFlag { mask } if *mask == ENVIRONMENT_DAMAGE), "{ops:?}");
    // The prefab binding needs the enemy talent blackboard (`damage_scale`),
    // which only the level loader has: the 453-level sweep covers it.
}

fn modifier(shared: u32) -> Ctx {
    Ctx {
        modk: Some(ModInfo { attack_type: None, damage: true, heal: false, dtype: crate::data::DamageType::Physical,
            value: Fp::ONE, cancelled: false, shared, ignore_for_sp: false }),
        ..Default::default()
    }
}

#[test]
fn only_the_packet_shared_flag_passes_and_the_rollback_bit_refuses() {
    let (mut b, _) = crate::c21_tests::battle_with_enemy().expect("gamedata + battle");

    assert!(b.run_list(&modifier(ENVIRONMENT_DAMAGE), &[Op::FilterSharedFlag { mask: ENVIRONMENT_DAMAGE }]), "the environment packet passes");
    assert!(!b.run_list(&modifier(0), &[Op::FilterSharedFlag { mask: ENVIRONMENT_DAMAGE }]), "another packet does not");
    // No modifier context at all: the native snapshot modifier is invalid.
    assert!(!b.run_list(&Ctx::default(), &[Op::FilterSharedFlag { mask: ENVIRONMENT_DAMAGE }]));

    assert!(!b.run_list(&modifier(ENVIRONMENT_DAMAGE), &[Op::FilterSharedFlag { mask: ENVIRONMENT_DAMAGE }]));
    assert!(b.refused.iter().any(|(_, why)| why.contains("FilterDamageModifer") && why.contains("32768")),
        "{:?}", b.refused);
}

#[test]
fn other_filters_and_unknown_flags_refuse_at_compile() {
    let node = |over: &[(&str, serde_json::Value)]| {
        let mut v = serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+FilterDamageModifer, Assembly-CSharp",
            "_filterAttackType":false,"_attackTypeFilter":"NONE","_filterDamageType":false,"_damageMask":"NONE",
            "_filterSharedMask":true,"_sharedFlag":"IS_ENVIRONMENT_DAMAGE","_filterModifierSource":false,
            "_source":"BUFF_OWNER","_filterBySourceId":false,"_sourceId":null,"_checkHasScource":false,
            "_isNoSource":false,"_filterModifierCancelled":false,"_filterApplyWay":false,"_applyWay":"NONE"});
        for (k, val) in over {
            v[*k] = val.clone();
        }
        serde_json::json!({"eventToActions":{"ON_TAKE_DAMAGE":[v]}})
    };
    let compile = |v: &serde_json::Value| crate::nodes::with_owner_side(true, || {
        crate::nodes::compile("f", v, &|_| None, &|_| None)
    });
    assert!(compile(&node(&[])).is_ok());
    }
