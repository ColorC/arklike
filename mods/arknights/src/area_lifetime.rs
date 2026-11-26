//! [STUB ProjectileLife/PeriodicAttack] Literal persistent and delayed areas.
use crate::{
    data::DamageType,
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
#[derive(Clone, Debug)]
pub enum Plan {
    Zone {
        duration: Fp,
        interval: Fp,
        radius: Fp,
        scale: Fp,
        dtype: DamageType,
        heal: Fp,
        slow: Option<(Fp, Fp)>,
        neural: Fp,
        stop_attack: bool,
        ground: bool,
        thunder: bool,
        chain_count: usize,
        chain_slow: Fp,
    },
    Bomb {
        targets: usize,
        delay: Fp,
        radius: Fp,
        scale: Fp,
        stun: Fp,
    },
    Alchemy {
        targets: usize,
        duration: Fp,
        radius: Fp,
        interval: Fp,
        ramp: Fp,
        scale: Fp,
        max_scale: Fp,
        scale_step: Fp,
        mods: Vec<(crate::attributes::Attr, Fp, Fp, Fp)>,
    },
}
impl Plan {
    /// [STUB ProjectileLife] The overall carrier has its own text operand;
    /// periodic attacks, slowdown and delayed-bomb stun are child effects.
    pub(crate) fn duration_clause(&self) -> Option<&'static str> {
        match self {
            Self::Zone { thunder: true, .. } => Some("duration"),
            Self::Zone { .. } | Self::Alchemy { .. } => Some("projectile_delay_time"),
            Self::Bomb { .. } => None, // Text gives no numeric bomb-delay operand.
        }
    }
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() || lv["durationType"].as_i64()? != 0 {
        return None;
    }
    let v = |k: &str| bb.get(k).copied().map(Fp::from_data);
    if text.starts_with("在攻击范围内生命值最多的") && text.contains("放置一枚炸弹")
    {
        // Assumption for the unstated bomb delay/radius: 3 s / 1.5 tiles.
        return Some(Plan::Bomb {
            targets: bb["max_target"] as usize,
            delay: Fp::from_int(3),
            radius: Fp::from_data(1.5),
            scale: v("atk_scale")?,
            stun: v("stun")?,
        });
    }
    if text.contains("向阻挡数最低的") && text.contains("效果逐渐提升") {
        use crate::attributes::Attr;
        return Some(Plan::Alchemy {
            targets: bb["max_target_token"] as usize,
            duration: v("projectile_delay_time")?,
            radius: Fp::from_data(1.5),
            interval: v("interval")?,
            ramp: v("max_stack_cnt")?,
            scale: v("atk_scale")?,
            max_scale: v("max_atk_scale")?,
            scale_step: v("atk_scale_per_interval")?,
            mods: vec![
                (Attr::Atk, v("atk")?, v("max_atk")?, v("atk_per_interval")?),
                (Attr::Def, v("def")?, v("max_def")?, v("def_per_interval")?),
                (
                    Attr::MagicResistance,
                    v("magic_resistance")?,
                    v("max_magic_resistance")?,
                    v("magic_resistance_per_interval")?,
                ),
            ],
        });
    }
    let saw = text.starts_with("停止攻击，向前掷出飞轮");
    let ghost = text.starts_with("停止攻击，向目标所在的位置释放感知灵体");
    let tinman = text.starts_with("投掷一个炼金单元");
    // [STUB ProjectileToTileAbility] A moving alchemy unit also owns healing
    // suppression, friendly recovery and lifetime extension. The compound
    // healing-special host below this compiler implements that full clause;
    // a stationary generic area must not consume only its damage fragment.
    if tinman&&text.contains("缓慢沿投掷方向移动"){return None;}
    let thunder = text.starts_with("立即寻找大范围内生命值最高的目标") && text.contains("雷暴区域");
    if !(saw || ghost || tinman || thunder) {
        return None;
    }
    Some(Plan::Zone {
        duration: v("projectile_delay_time")?,
        interval: v("interval").unwrap_or(Fp::ONE),
        radius: v("projectile_range").unwrap_or(Fp::from_data(1.7)),
        scale: v("atk_scale")?,
        dtype: if saw {
            DamageType::Physical
        } else {
            DamageType::Magical
        },
        heal: v("hp_recovery_per_sec_ratio").unwrap_or(Fp::ZERO),
        slow: if saw {
            Some((v("move_speed")?, v("slow_down_duration")?))
        } else {
            None
        },
        neural: v("atk_scale_ep").unwrap_or(Fp::ZERO),
        stop_attack: saw || ghost,
        ground: tinman,
        thunder,
        chain_count: bb.get("chain.max_target").copied().unwrap_or(1.0) as usize,
        chain_slow: v("sluggish").unwrap_or(Fp::ZERO),
    })
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    // TEXT skchr_pasngr_3 duration,interval "持续{duration}秒…每{interval}秒";
    // TEXT skchr_tinman_2,skchr_thorn2_3 projectile_delay_time "在…秒内".
    // TEXT skchr_hbound_1,skchr_hbound_2 (new in rule-spec gamedata) "投掷一个炼金单元，在{projectile_delay_time}秒内…".
    #[test]
    fn selected_carrier_operands_are_separate_from_all_periodic_children() {
        let d = crate::c10e_tests::data().expect("game data");
        let mut callers = std::collections::BTreeSet::new();
        let mut levels = std::collections::BTreeMap::<&str, usize>::new();
        for (sid, skill) in d.skill_table.as_object().unwrap() {
            for lv in skill["levels"].as_array().unwrap() {
                let Some(p) = compile(lv) else { continue };
                callers.insert(sid.as_str());
                *levels.entry(sid.as_str()).or_default() += 1;
                let bb = blackboard(&lv["blackboard"]);
                match &p {
                    Plan::Zone { duration, interval, thunder, .. } => {
                        let key = p.duration_clause().unwrap();
                        assert_eq!(*duration, Fp::from_data(bb[key]));
                        if *thunder {
                            assert_eq!(key, "duration");
                            assert_eq!(*interval, Fp::from_data(bb["interval"]));
                            assert!(*duration > *interval);
                        }
                    }
                    Plan::Alchemy { duration, .. } => assert_eq!(*duration,
                        Fp::from_data(bb[p.duration_clause().unwrap()])),
                    Plan::Bomb { .. } => assert!(p.duration_clause().is_none(),
                        "the bomb delay cannot stand in for the target's stun lifetime"),
                }
            }
        }
        assert_eq!(callers, ["skchr_bdhkgt_2", "skchr_christ_2", "skchr_cqbw_3", "skchr_hbound_1", "skchr_hbound_2",
            "skchr_pasngr_3", "skchr_thorn2_3", "skchr_tinman_1", "skchr_tinman_2"].into_iter().collect());
        for (sid, count) in levels {
            assert_eq!(count, d.skill_table[sid]["levels"].as_array().unwrap().len(),
                "{sid}: every selected skill level must keep its carrier operands");
        }
    }
    #[test]
    fn unrelated_periodic_text_is_not_accepted() {
        assert!(compile(
            &serde_json::json!({"description":"每秒造成伤害","durationType":0,"blackboard":[]})
        )
        .is_none());
    }
    #[test]
    fn elemental_damage_uses_its_own_filters_and_ignores_armor() {
        use crate::template::DamageMask;
        assert!(DamageMask::ALL.has(DamageType::Elemental));
        assert!(DamageMask::parse(true, "ELEMENT")
            .unwrap()
            .has(DamageType::Elemental));
        assert!(!DamageMask::parse(true, "ANY_ATTACK_EXCEPT_ELEMENT")
            .unwrap()
            .has(DamageType::Elemental));
        assert!(
            crate::damage_context::DamageMask::parse(&serde_json::json!("ELEMENT"))
                .unwrap()
                .contains(DamageType::Elemental)
        );
        assert_eq!(
            crate::systems::damage::calculate_damage_internal(
                Fp::from_int(100),
                DamageType::Elemental,
                Fp::from_int(500),
                Fp::from_int(100),
                Fp::ZERO,
                Fp::ZERO
            ),
            Fp::from_int(100)
        );
    }
}
