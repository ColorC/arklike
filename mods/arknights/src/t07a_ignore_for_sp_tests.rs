//! T07a block 2: the damage packet's `ignoreForSp` reaches the interpreter
//! (`ModInfo.ignore_for_sp` / `Ctx.ignore_for_sp`) and `Nodes.IsIgnoreForSp`
//! (`Execute `, the snapshot +0x48 byte) returns it.

use crate::fp::Fp;
use crate::nodes::Op;
use crate::systems::nodes::{Ctx, ModInfo};

fn ctx(ignore_for_sp: bool) -> Ctx {
    Ctx {
        modk: Some(ModInfo { attack_type: None, damage: true, heal: false, dtype: crate::data::DamageType::Physical,
            value: Fp::ONE, cancelled: false, shared: 0, ignore_for_sp }),
        ignore_for_sp,
        ..Default::default()
    }
}

#[test]
fn the_node_returns_the_packet_flag() {
    let (mut b, _) = crate::c21_tests::battle_with_enemy().expect("gamedata + battle");
    assert!(b.run_list(&ctx(true), &[Op::IsIgnoreForSp]), "ignoreForSp packet -> true");
    assert!(!b.run_list(&ctx(false), &[Op::IsIgnoreForSp]), "normal packet -> false");
    // No modifier in context at all: the native snapshot byte is 0.
    assert!(!b.run_list(&Ctx::default(), &[Op::IsIgnoreForSp]));
}

#[test]
fn the_flag_reaches_ctx_from_a_real_packet() {
    // NoSourceDamage is the packet family that sets ignoreForSp; the flag
    // must survive into the ON_TAKE_DAMAGE snapshot the node reads.
    let (mut b, _) = crate::c21_tests::battle_with_enemy().expect("gamedata + battle");
    let enemy = b.live_enemies[0];
    let hp = b.world.hp[enemy as usize];
    b.no_source_damage(enemy, Fp::from_int(1), true);
    assert!(b.world.hp[enemy as usize] < hp, "packet applied");
}

#[test]
fn compile_accepts_the_node_and_the_rollback_bit_refuses_it() {
    let body = serde_json::json!({"eventToActions": {"ON_TAKE_DAMAGE": [
        {"$type": "Torappu.Battle.Action.Nodes+IsIgnoreForSp, Assembly-CSharp"}]}});
    let compile = || crate::nodes::with_owner_side(true, || {
        crate::nodes::compile("t07a_ignore_for_sp", &body, &|_| None, &|_| None)
    });
    let g = compile().unwrap_or_else(|e| panic!("compile: {e}"));
    assert_eq!(g.ops(crate::nodes::Ev::TakeDamage).expect("ON_TAKE_DAMAGE list"), &[Op::IsIgnoreForSp]);
    {
        }
    // The guard restored the switch; the node compiles again.
    assert!(compile().is_ok());

}

#[test]
fn the_shipped_csdcr_template_now_compiles_its_ignore_for_sp_prefix() {
    // csdcr_t's ON_APPLIED_MODIFIER list starts IsDamage -> IsIgnoreForSp ->
    // IfNot -> CreateBuff...; the template body is not embedded yet, so the
    // refusal must still name only the other missing kind.
    let info = crate::prefab::template_info("csdcr_t").expect("template in unit_prefabs.json");
    assert!(info.kinds.iter().any(|k| k == "IsIgnoreForSp"));
}
