//! [STUB AbilityParallelGroup/RangedHeal/ProjectileToTileAbility]
//! Compound healing operations, with shared carriers and settlement paths.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
#[derive(Clone, Debug)]
pub enum Plan {
    HitHeal {
        attack: Fp,
        heal: Fp,
    },
    Beam {
        heal: Fp,
        uses: u32,
    },
    ChainHot {
        loss: Fp,
        hot: Fp,
        duration: Fp,
        self_scale: Fp,
    },
    Zone {
        heal_received: Fp,
        hp_regen: Fp,
        ratio_regen: Fp,
        duration: Fp,
        damage: Fp,
        growth: Fp,
        speed: Fp,
        radius: Fp,
        moving: Fp,
        heal: Fp,
        extend: Fp,
    },
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() || bb.values().any(|v| !v.is_finite()) {
        return None;
    }
    let v = |k: &str| bb.get(k).copied().map(Fp::from_data);
    if text.starts_with("下次攻击造成") && text.contains("且恢复周围一名友方单位")
    {
        Some(Plan::HitHeal {
            attack: v("atk_scale")?,
            heal: v("heal_scale")?,
        })
    } else if text.starts_with("立即朝正前方发射") && text.contains("首个目标") {
        Some(Plan::Beam {
            heal: v("heal_scale")?,
            uses: bb.get("skill_max_trigger_time").copied()? as u32,
        })
    } else if text.starts_with("流失") && text.contains("迷彩") && text.contains("每秒受到治疗量")
    {
        Some(Plan::ChainHot {
            loss: v("turdus_s2[self_damage].hp_ratio")?,
            hot: v("turdus_s2[continues_heal].heal_scale")?,
            duration: v("bonus_duration")?,
            self_scale: Fp::ONE,
        })
    } else if text.starts_with("投掷一个炼金单元") && text.contains("缓慢沿投掷方向移动")
    {
        Some(Plan::Zone {
            heal_received: v("heal_scale")?,
            hp_regen: v("hp_recovery_per_sec")?,
            ratio_regen: v("hp_recovery_per_sec_by_max_hp_ratio")?,
            duration: v("projectile_delay_time")?,
            damage: v("atk_scale")?,
            growth: v("value")?,
            speed: v("projectile_move_speed")?,
            radius: v("projectile_range")?,
            moving: v("remaining_time")?,
            heal: v("hp_recovery_per_sec_ratio_chr")?,
            extend: Fp::ZERO,
        })
    } else {
        None
    }
}
