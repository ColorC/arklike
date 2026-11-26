//! [STUB Talent.GenerateAttackBlackboard/AbstractBasicAttack.DoSetData]
//! Resolve and account the exact projected row together. Combat and ranged
//! slots have independent mode indices; equal-to-one operands still get read.
use crate::{
    data::EnemyTemplate,
    prefab::{EnemyPrefab, ModeAtkScale},
};

pub(crate) fn scale_row<'a>(
    t: &'a EnemyTemplate,
    p: &EnemyPrefab,
    mode: usize,
    scale: &ModeAtkScale,
) -> Option<&'a (String, f64, Option<String>)> {
    crate::enemy_attack_multitarget_mode_payload_hosts::projected(
        t,
        p,
        mode,
        &format!("{}{}", scale.prefix, scale.key),
    )
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../ak_game/tests/support/text_enemy_attack_board_scale_hosts_runtime.rs"]
mod tests;
