//! [STUB enemy_mhboar_t_listener/enemy_mhboar_t[trigger]] Literal Rush:
//! after predelay, add move_speed every interval, at most trig_cnt layers.
//! The control listeners live with the ability so levitate/block/stun can
//! still stop a fully accelerated rush; trigger count is a speed-layer cap.
use crate::prefab::PrefabBuff;
pub(crate) fn rush_listener(b: &PrefabBuff) -> bool {
    b.template.starts_with("enemy_mhboar_t_listener[") || b.template == "enemy_mhboar_t[trigger]"
}
pub(crate) fn rush_stack_cap(
    b: &PrefabBuff,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Option<i64>, String> {
    if b.key != "mhboar_t[core]" || b.template != "empty" {
        return Ok(None);
    }
    let cap = bb("trig_cnt").ok_or("Rush trig_cnt missing")?;
    if !cap.is_finite() || cap < 1. || cap.fract() != 0. {
        return Err("Rush trig_cnt must be a positive count".into());
    }
    Ok(Some(cap as i64))
}

/// [STUB enemy_mhkryk_weakness] "背面以外所受伤害大幅降低":
/// same-column attacks arrive from the sides and are protected too.
/// Keep the actual rear check and the mode-owned Buff lifetime unchanged.
pub(crate) fn shield_side_guard(b: &PrefabBuff, graph: &mut crate::nodes::Graph) {
    if b.template != "enemy_mhkryk_weakness" {
        return;
    }
    for (event, actions) in &mut graph.events {
        if *event != crate::nodes::Ev::TakeDamage {
            continue;
        }
        for action in actions {
            if let crate::nodes::Op::GridFace {
                want: crate::facing::FaceType::Front,
                same,
                ..
            } = action
            {
                *same = crate::facing::FaceType::Front;
            }
        }
    }
}
