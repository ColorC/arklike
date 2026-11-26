//! [STUB ListenAmmoConsumeAbility/AOEDamage] Literal equipped projectile clauses.
//! The native projectile owns ordinary reach/stop damage and its trace scale.
use crate::{fp::Fp, opcomp::TalentObjs};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum Kind {
    AftershockMark {
        chance: f64,
        bomb: Fp,
        stun: Fp,
        radius: Fp,
    },
    AmmoBombardment {
        heal: Fp,
        chance: f64,
        scale: Fp,
        radius: Fp,
    },
}
fn n(v: f64) -> String {
    format!("{v:.4}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}
pub(crate) fn compile(text: &str, bb: &BTreeMap<String, f64>, o: &TalentObjs) -> Option<Kind> {
    if bb.len() == 5 && ["attack@main_atk_scale", "attack@prob", "attack@bomb_atk_scale", "attack@stun", "attack@range_radius"].iter().all(|k| bb.contains_key(*k))
        && o.comps.iter().any(|c| c.class == "PassiveBuffAbility")
        && text == format!("攻击时对主目标的攻击力提升至{}%并为其附着残影，残影受到维什戴尔的余震影响时有{}%概率爆炸，对周围所有敌人造成{}%攻击力的物理伤害并使其晕眩{}秒", n(bb["attack@main_atk_scale"]*100.0), n(bb["attack@prob"]*100.0), n(bb["attack@bomb_atk_scale"]*100.0), n(bb["attack@stun"])) {
        return Some(Kind::AftershockMark { chance: bb["attack@prob"], bomb: Fp::from_data(bb["attack@bomb_atk_scale"]), stun: Fp::from_data(bb["attack@stun"]), radius: Fp::from_data(bb["attack@range_radius"]) });
    }
    if bb.len() == 4 && ["hp_ratio", "prob", "aoe_atk_scale", "damage_scale"].iter().all(|k| bb.contains_key(*k))
        && bb["aoe_atk_scale"] == bb["damage_scale"]
        && o.comps.iter().any(|c| c.class == "ListenAmmoConsumeAbility")
        && text == format!("在场时，每当有友方干员的弹药被消耗就会回复自身{}%生命值，并有{}%概率立即对该干员攻击范围的敌人召唤一次轰炸，造成相当于自身攻击力{}%的物理溅射伤害",n(bb["hp_ratio"]*100.0),n(bb["prob"]*100.0),n(bb["aoe_atk_scale"]*100.0)) {
        // [STUB MultiRangedAttack/HitBehaviour] TalentBomb's actual projectile
        // CircleRange, data/projectile_hits.json projectile_chr_angel2_t1.
        // This is an asset operand, not a replacement for consumer attack range.
        return Some(Kind::AmmoBombardment { heal: Fp::from_data(bb["hp_ratio"]), chance: bb["prob"], scale: Fp::from_data(bb["aoe_atk_scale"]), radius: Fp::from_data(1.2999999523162842) });
    }
    None
}
