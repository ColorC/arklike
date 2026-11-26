//! [STUB ActiveBuffAbility/AuraAbility] Literal duration area modes.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Talent {
    pub slow: Fp,
    pub ratio: Fp,
    pub duration: Fp,
    pub max_stack: i32,
}

#[derive(Clone, Debug)]
pub enum Plan {
    Ascalon {
        atk: Fp,
        slow: Fp,
        radius: Fp,
        talent: Option<Talent>,
    },
    Swire {
        scale: Fp,
        talent_atk: Fp,
    },
    Siege {
        atk: Fp,
        max_target: u32,
        sp_recovery: Fp,
        ally_count: usize,
    },
    Leizi {
        attack_scale: Fp,
        current_scale: Fp,
        radius: Fp,
        prob: Fp,
        base_attack_time: Fp,
        tremble: Fp,
    },
}

pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() || lv["durationType"].as_i64()? != 0 {
        return None;
    }
    if text.starts_with("攻击力") && text.contains("地面敌人移动速度") && text.contains("被击倒时")
    {
        return Some(Plan::Ascalon {
            atk: Fp::from_data(bb["atk"]),
            slow: Fp::from_data(bb["move_speed"]),
            radius: Fp::from_data(bb["range_radius"]),
            talent: None,
        });
    }
    if text.starts_with("第一天赋生效范围") && text.contains("效果提升") {
        return Some(Plan::Swire {
            scale: Fp::from_data(bb["talent_scale"]),
            talent_atk: Fp::ZERO,
        });
    }
    if text.starts_with("被动效果：天赋一生效范围内") && text.contains("攻击目标数")
    {
        return Some(Plan::Siege {
            atk: Fp::from_data(bb["atk"]),
            max_target: bb["attack@max_target"] as u32,
            sp_recovery: Fp::from_data(bb["sp_recovery_per_sec"]),
            ally_count: bb["buff_stack_cnt"] as usize,
        });
    }
    if text.starts_with("攻击范围扩大") && text.contains("流动三格") && text.contains("电流") {
        return Some(Plan::Leizi {
            attack_scale: Fp::from_data(bb["attack@atk_scale_s3"]),
            current_scale: Fp::from_data(bb["attack@atk_scale_current"]),
            radius: Fp::from_data(bb["attack@range_radius"]),
            prob: Fp::from_data(bb["prob"]),
            base_attack_time: Fp::from_data(bb["base_attack_time"]),
            tremble: Fp::from_data(bb["not_combat"]),
        });
    }
    None
}

pub(crate) fn bind(
    skill: &mut crate::skill::SkillDef,
    character: &Value,
    squad: &crate::snapshot::SquadChar,
) {
    let Some(plan) = skill.prefab.as_ref().and_then(|p| p.area_mode.clone()) else {
        return;
    };
    let needs_talent = match plan.as_ref() {
        Plan::Ascalon { talent: None, .. } => true,
        Plan::Swire { talent_atk, .. } => *talent_atk == Fp::ZERO,
        _ => false,
    };
    if !needs_talent {
        return;
    }
    let Some(candidate) = character["talents"]
        .as_array()
        .and_then(|talents| talents.first())
        .and_then(|talent| {
            crate::optalent::active_candidate(
                talent,
                squad.evolve_phase as i64,
                squad.level,
                squad.potential_rank,
            )
        })
    else {
        return;
    };
    let bb = blackboard(&candidate["blackboard"]);
    let plan = std::sync::Arc::make_mut(
        std::sync::Arc::make_mut(skill.prefab.as_mut().unwrap())
            .area_mode
            .as_mut()
            .unwrap(),
    );
    match plan {
        Plan::Ascalon { talent: slot, .. } => {
            *slot = Some(Talent {
                slow: Fp::from_data(bb["move_speed"]),
                ratio: Fp::from_data(bb["atk_ratio"]),
                duration: Fp::from_data(bb["debuff_duration"]),
                max_stack: bb["max_stack_cnt"] as i32,
            })
        }
        Plan::Swire { talent_atk, .. } => *talent_atk = Fp::from_data(bb["atk"]),
        Plan::Siege { .. } => {}
        Plan::Leizi { .. } => {}
    }
}
