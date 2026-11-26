//! [STUB MultiTargetAttackAbility] Literal area/target-count skill operands.
//! Text determines the affected objects; blackboards supply level values.
use crate::{
    data::DamageType,
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct ComplexPlan {
    pub fear: Fp,
    pub splash: Fp,
    pub element_ratio: Fp,
    pub talent_dot: Fp,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub targets: usize,
    pub complex: Option<ComplexPlan>,
    pub scale: Fp,
    pub types: Vec<DamageType>,
    pub times: u32,
    pub ground: bool,
    pub flying_scale: Fp,
    pub penetration: Fp,
    pub cost: i64,
    pub kill_cost: i64,
    pub execute_marked: Option<&'static str>,
    pub lose_talent_stack: bool,
    pub element: Option<(u8, Fp)>,
    pub nonburst_first: Option<u8>,
    pub talent_scale: Option<Fp>,
    pub first_talent_scale: Option<Fp>,
    pub first_talent_targets: usize,
    pub res_debuff: Option<(Fp, Fp)>,
    pub chain: bool,
    pub consume_full: bool,
    pub next_attack: bool,
    pub splash: Option<Fp>,
    pub extra_magic: Option<Fp>,
    pub root: Option<Fp>,
    pub unblocked_first: bool,
    pub inherit_dtype: bool,
    pub stun: Option<Fp>,
    pub ally_evade: Option<(Fp, Fp)>,
    pub neural_elemental: bool,
    pub dot: Option<(Fp, Fp)>,
    pub illumination: Option<(Fp, Fp)>,
    pub splash_each: bool,
    pub levitate_down: Option<Fp>,
    pub talent_mark: Option<(Fp, Fp)>,
    pub bonus_physical: Option<(Fp, usize, Fp)>,
    pub chain_once: bool,
    pub chain_decay: Fp,
    pub sluggish: Option<Fp>,
    pub pedro_trigger: Option<Fp>,
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() || lv["durationType"].as_i64()? != 0 {
        return None;
    }
    let next_attack = text.starts_with("下次攻击时连续射击")
        || text.starts_with("下一次的攻击力提升至") && text.contains("额外攻击一次")
        || text.starts_with("下次攻击的攻击力提升至") && text.contains("连续攻击两次")
        || text.starts_with("下一次攻击变为攻击力") && text.contains("二连击")
        || text.starts_with("下一次攻击造成相当于攻击力") && text.contains("损伤")
        || text.starts_with("下次攻击造成相当于攻击力") && text.contains("第一天赋伤害倍率")
        || text.starts_with("下次攻击造成相当于攻击力") && text.contains("额外选择目标周围最多")
        || text.starts_with("下次攻击的攻击力提高至") && text.contains("额外对前方另一名敌人")
        || text.starts_with("下次攻击的攻击力提高至") && text.contains("溅射范围扩大")
        || text.starts_with("下一次攻击溅射范围扩大")
        || text.starts_with("下次攻击时造成") && text.contains("照明区域")
        || text.starts_with("下次攻击的攻击力提升至") && text.contains("优先攻击没有被阻挡的目标")
        || text.starts_with("下次攻击时攻击力提升至") && text.contains("个目标间跳跃")
        || text.starts_with("下次攻击的攻击力提升至") && text.contains("触发型效果");
    let simple = next_attack
        || text.starts_with("立即以") && text.contains("无视敌人")
        || text.starts_with("对周围最多") && text.contains("对飞行单位的攻击力系数加倍")
        || text.starts_with("立即对周围最多")
            && text.contains("神经损伤爆发期间则改为造成元素伤害")
        || text.starts_with("溅射范围扩大且立即对攻击范围内") && text.contains("6秒内每秒")
        || text.starts_with("对攻击范围内所有敌人造成")
        || text.starts_with("对前方范围内最多") && text.contains("物理和")
        || text.starts_with("对前方三格范围内至多")
        || text.starts_with("对前方范围内最多") && text.contains("法术伤害，并令其晕眩")
        || text.starts_with("对前方范围内一名敌人造成")
            && text.contains("技能结束后损失一层第二天赋加成")
        || text.starts_with("立即获得") && text.contains("物理闪避") && text.contains("对周围最多")
        || text.starts_with("立即获得") && text.contains("并对攻击范围至多")
        || text.starts_with("立即获得")
            && text.contains("对十字范围内")
            && text.contains("消灭其中")
        || text.starts_with("攻击范围扩大，立即对攻击范围内的所有敌人")
        || text.starts_with("立即发射箭矢对目标")
        || text.starts_with("对敌人造成一次相当于攻击力") && text.contains("凋亡损伤爆发期间")
        || text.starts_with("对目标造成") && text.contains("消耗所有充能")
        || text.starts_with("对周围至多")
            && text.contains("第一天赋")
            && text.contains("结束浮空");
    if !simple {
        return None;
    }
    if bb.keys().any(|k| {
        !matches!(
            k.as_str(),
            "atk_scale"
                | "atk_scale_down"
                | "atk_scale_2"
                | "multi_atk_scale"
                | "multi_times"
                | "max_target"
                | "show_max_target"
                | "cnt"
                | "ct"
                | "times"
                | "def_penetrate_fixed"
                | "ep_damage_ratio"
                | "fear"
                | "cutter_s_2[drone].atk_scale"
                | "cost"
                | "magic_resistance"
                | "duration"
                | "talent_scale"
                | "talent_range_flag"
                | "ability_range_radius"
                | "ranged@atk_scale"
                | "stun"
                | "flamtl_s_2.prob"
                | "flamtl_s_2.duration"
                | "max_target_cnt"
                | "liesel_s_2[dot].duration"
                | "liesel_s_2[dot].atk_scale"
                | "projectile_range"
                | "projectile_delay_time"
                | "element_atk_scale"
                | "pasngr_s_1.atk_scale"
                | "pasngr_s_1.sluggish"
                | "pasngr_s_1.max_target"
                | "debuff_atk_scale"
        )
    }) {
        return None;
    }
    let magical = text.contains("法术伤害")
        && !text.contains("另一名敌人")
        && !text.contains("受到法术伤害时");
    let physical = text.contains("物理");
    let types = if magical && physical {
        vec![DamageType::Physical, DamageType::Magical]
    } else {
        vec![if magical {
            DamageType::Magical
        } else {
            DamageType::Physical
        }]
    };
    let complex = if text.starts_with("对敌人造成一次相当于攻击力") {
        Some(ComplexPlan {
            fear: Fp::from_data(bb["fear"]),
            splash: Fp::from_data(bb["projectile_range"]),
            element_ratio: Fp::from_data(bb["ep_damage_ratio"]),
            talent_dot: Fp::from_data(bb["element_atk_scale"]),
        })
    } else {
        None
    };
    let element = if complex.is_some() {
        None
    } else if text.contains("凋亡损伤") {
        Some(4)
    } else if text.contains("灼燃损伤") {
        Some(3)
    } else {
        None
    };
    let bonus_physical = (text.starts_with("下次攻击造成相当于攻击力")
        && text.contains("额外选择目标周围最多"))
    .then(|| {
        (
            Fp::from_data(bb["atk_scale_2"]),
            bb["show_max_target"] as usize,
            Fp::from_data(1.7),
        )
    });
    Some(Plan {
        complex,
        targets: if bonus_physical.is_some() {
            1
        } else {
            bb.get("max_target")
                .or_else(|| bb.get("max_target_cnt"))
                .or_else(|| bb.get("pasngr_s_1.max_target"))
                .copied()
                .map(|n| n as usize)
                .unwrap_or_else(|| {
                    if text.contains("所有敌人") {
                        usize::MAX
                    } else if text.contains("十字范围内最多6名") {
                        6
                    } else {
                        1
                    }
                })
        },
        scale: Fp::from_data(*bb
            .get("atk_scale")
            .or_else(|| bb.get("multi_atk_scale"))
            .or_else(|| bb.get("pasngr_s_1.atk_scale"))?),
        types,
        times: if text.contains("个目标间跳跃") {
            bb["pasngr_s_1.max_target"] as u32
        } else if text.contains("消耗所有充能") {
            1
        } else if text.contains("三次") {
            3
        } else if text.contains("两次")
            || next_attack
                && (text.contains("射击2次")
                    || text.contains("额外攻击一次")
                    || text.contains("二连击"))
        {
            2
        } else if let Some(times) = bb.get("multi_times") {
            *times as u32
        } else {
            bb.get("times").copied().unwrap_or(1.0) as u32
        },
        ground: text.contains("地面敌人"),
        flying_scale: Fp::from_data(
            bb.get("cutter_s_2[drone].atk_scale")
                .copied()
                .unwrap_or(1.0),
        ),
        penetration: Fp::from_data(bb.get("def_penetrate_fixed").copied().unwrap_or(0.0)),
        cost: if text.contains("击败敌人后部署费用回复") {
            0
        } else {
            bb.get("cost").copied().unwrap_or(0.0) as i64
        },
        kill_cost: if text.contains("击败敌人后部署费用回复") {
            bb.get("cost").copied().unwrap_or(0.0) as i64
        } else {
            0
        },
        execute_marked: text.contains("消灭其中").then_some("saga_t_1"),
        lose_talent_stack: text.contains("技能结束后损失一层第二天赋加成"),
        element: match element {
            Some(e) => Some((e, Fp::from_data(*bb.get("ep_damage_ratio")?))),
            None => None,
        },
        nonburst_first: if text.contains("优先攻击未处于损伤爆发期间") {
            Some(element?)
        } else {
            None
        },
        talent_scale: bb.get("talent_scale").copied().map(Fp::from_data),
        first_talent_scale: None,
        first_talent_targets: 1,
        res_debuff: bb
            .get("magic_resistance")
            .map(|&v| (Fp::from_data(v), Fp::from_data(bb["duration"]))),
        chain: text.contains("每次弹射减少1次攻击次数") || text.contains("个目标间跳跃"),
        consume_full: text.contains("消耗所有充能"),
        next_attack,
        // Assumption when prose omits the splash radius: 1.7 tiles.
        splash: (text.contains("溅射范围扩大")).then(|| {
            Fp::from_data(
                bb.get("ability_range_radius")
                    .or_else(|| bb.get("projectile_range"))
                    .copied()
                    .unwrap_or(1.7),
            )
        }),
        extra_magic: bb.get("ranged@atk_scale").copied().map(Fp::from_data),
        root: text.contains("束缚").then(|| Fp::from_data(bb["duration"])),
        unblocked_first: text.contains("优先攻击没有被阻挡"),
        inherit_dtype: next_attack && !physical && !magical,
        stun: bb.get("stun").copied().map(Fp::from_data),
        ally_evade: bb
            .get("flamtl_s_2.prob")
            .map(|&v| (Fp::from_data(v), Fp::from_data(bb["flamtl_s_2.duration"]))),
        neural_elemental: text.contains("神经损伤爆发期间则改为造成元素伤害"),
        dot: bb.get("liesel_s_2[dot].atk_scale").map(|&v| {
            (
                Fp::from_data(v),
                Fp::from_data(bb["liesel_s_2[dot].duration"]),
            )
        }),
        illumination: text.contains("照明区域").then(|| {
            (
                Fp::from_data(bb["projectile_range"]),
                Fp::from_data(bb["projectile_delay_time"]),
            )
        }),
        splash_each: text.starts_with("溅射范围扩大且立即对攻击范围内"),
        levitate_down: (text.starts_with("对周围至多") && text.contains("结束浮空"))
            .then(|| Fp::from_data(bb["atk_scale_down"])),
        talent_mark: None,
        bonus_physical,
        chain_once: text.contains("个目标间跳跃"),
        chain_decay: if text.contains("个目标间跳跃") {
            Fp::from_data(0.85)
        } else {
            Fp::ONE
        },
        sluggish: bb.get("pasngr_s_1.sluggish").copied().map(Fp::from_data),
        pedro_trigger: (text.contains("受到法术伤害时")
            && text.contains("触发型效果"))
        .then(|| Fp::from_data(bb["debuff_atk_scale"])),
    })
}

/// [STUB Talent._applyTalentScale] Selected first-talent blackboards supply
/// Mizuki's base scale and Chongyue's guaranteed marker scale/duration.
pub(crate) fn bind(
    skill: &mut crate::skill::SkillDef,
    character: &Value,
    squad: &crate::snapshot::SquadChar,
) {
    if skill
        .prefab
        .as_ref()
        .and_then(|p| p.multi_target.as_ref())
        .is_none_or(|p| p.talent_scale.is_none() && p.levitate_down.is_none())
    {
        return;
    }
    let selected = character["talents"]
        .as_array()
        .and_then(|ts| ts.first())
        .and_then(|t| {
            crate::optalent::active_candidate(
                t,
                squad.evolve_phase as i64,
                squad.level,
                squad.potential_rank,
            )
        });
    let Some(candidate) = selected else {
        return;
    };
    let board = blackboard(&candidate["blackboard"]);
    let plan = std::sync::Arc::make_mut(
        std::sync::Arc::make_mut(skill.prefab.as_mut().unwrap())
            .multi_target
            .as_mut()
            .unwrap(),
    );
    if plan.talent_scale.is_some() {
        plan.first_talent_scale = Some(Fp::from_data(board["attack@mizuki_t_1.atk_scale"]));
        // [STUB ModifyAbilityBlackboard] The selected talent owns its count;
        // the original sentence's single recipient is the ordinary base case.
        plan.first_talent_targets=board.get("attack@max_target").copied().unwrap_or(1.).max(1.) as usize;
    }
    if plan.levitate_down.is_some() {
        plan.talent_mark = Some((
            Fp::from_data(board["damage_scale"]),
            Fp::from_data(board["up_duration"]),
        ));
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn compound_or_unknown_clauses_are_not_silently_accepted() {
        let lv = serde_json::json!({"description":"对攻击范围内所有敌人造成{atk_scale}伤害","durationType":0,"blackboard":[{"key":"atk_scale","value":2.0},{"key":"unknown","value":1.0}]});
        assert!(compile(&lv).is_none());
    }
    #[test]
    fn next_attack_keeps_explicit_splash_and_inherited_damage_type() {
        let lv = serde_json::json!({"description":"下次攻击的攻击力提高至{atk_scale:0%}且溅射范围扩大","durationType":0,"blackboard":[{"key":"atk_scale","value":2.4},{"key":"ability_range_radius","value":1.5}]});
        let p = compile(&lv).unwrap();
        assert!(p.next_attack && p.inherit_dtype);
        assert_eq!(p.splash, Some(Fp::from_data(1.5)));
        assert_eq!(p.scale, Fp::from_data(2.4));
    }
    #[test]
    fn multi_hit_and_kill_cost_use_their_own_blackboard_keys() {
        let fang = serde_json::json!({"description":"下一次攻击变为攻击力{atk_scale:0%}的二连击，且击败敌人后部署费用回复+{cost}","durationType":0,"blackboard":[{"key":"atk_scale","value":1.8},{"key":"cost","value":1.0},{"key":"cnt","value":3.0}]});
        let p = compile(&fang).unwrap();
        assert!(p.next_attack && p.inherit_dtype);
        assert_eq!((p.times, p.cost, p.kill_cost), (2, 0, 1));
        let noir = serde_json::json!({"description":"对前方范围内一名敌人造成{multi_times}次相当于攻击力{multi_atk_scale:0%}的物理伤害。技能结束后损失一层第二天赋加成,可充能{cnt}次","durationType":0,"blackboard":[{"key":"multi_atk_scale","value":1.8},{"key":"multi_times","value":7.0},{"key":"cnt","value":2.0}]});
        let p = compile(&noir).unwrap();
        assert_eq!(p.scale, Fp::from_data(1.8));
        assert_eq!((p.times, p.lose_talent_stack), (7, true));
    }
}
