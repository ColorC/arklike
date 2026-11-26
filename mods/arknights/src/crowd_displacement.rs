//! [STUB ForceMove/HarpoonProjectile] Literal push/pull skill clauses.
//! Force strength comes from `force` / `attack@force`, damage and control
//! from the selected skill-table level. This is shared by all such skills.
use crate::{
    attributes::{Attr, FormulaItem},
    data::DamageType,
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Next,
    Instant,
    Mode,
    Tether,
    Vortex,
    Wave,
    Snow,
}
#[derive(Clone, Debug)]
pub struct AttackTalent {
    pub scale: Fp,
    pub target_atk: Fp,
    pub duration: Fp,
}
#[derive(Clone, Debug)]
pub struct SnowTalent {
    pub damage: Fp,
    pub slow: Fp,
    pub max_layers: usize,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub trigger: Trigger,
    pub pull: bool,
    pub force: Fp,
    pub shift_duration: Fp,
    pub scale: Fp,
    pub dtype: DamageType,
    pub targets: usize,
    pub sluggish: Fp,
    pub stun: Fp,
    pub cold: Fp,
    pub move_slow: Fp,
    pub debuff_time: Fp,
    pub wall_stun: Fp,
    pub brush_stun: Fp,
    pub duration: Fp,
    pub interval: Fp,
    pub end_scale: Fp,
    pub distance_damage: Fp,
    pub distance_life: Fp,
    pub splash: bool,
    pub radial: bool,
    pub dash: bool,
    pub chain: usize,
    pub chain_radius: Fp,
    pub farthest: bool,
    pub times: u32,
    pub talent_probability: Option<Fp>,
    pub attack_talent: Option<AttackTalent>,
    pub mods: Vec<(Attr, FormulaItem, Fp)>,
    pub magic_scale: Fp,
    pub charge: Fp,
    pub distance_interval: Fp,
    pub max_distance: Fp,
    pub cannon: bool,
    pub snow_tiles: usize,
    pub snow_talent: Option<SnowTalent>,
}
impl Plan {
    pub fn infinite(&self) -> bool {
        matches!(
            self.trigger,
            Trigger::Next | Trigger::Instant | Trigger::Wave | Trigger::Snow
        )
    }
}

pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() || !(bb.contains_key("force") || bb.contains_key("attack@force")) {
        return None;
    }
    // Token/trap inventory and attack-triggered companions belong to their
    // own ordinary token host; a force key must not swallow those clauses.
    if ["被动效果", "金币", "召唤", "若将其击倒", "范围外"]
        .iter()
        .any(|s| text.contains(s))
    {
        return None;
    }
    let get = |key: &str, default: f64| Fp::from_data(bb.get(key).copied().unwrap_or(default));
    let count = |key: &str, default: usize| bb.get(key).map_or(default, |n| (*n).max(0.0) as usize);
    let next = text.contains("下次攻击") || text.contains("下一次攻击");
    let trigger = if next {
        Trigger::Next
    } else if text.contains("龙卷风") {
        Trigger::Vortex
    } else if text.contains("之后每1.5秒") {
        Trigger::Tether
    } else if text.contains("贯穿箭矢") {
        Trigger::Wave
    } else if text.contains("积雪") {
        Trigger::Snow
    } else if bb.contains_key("attack@force") {
        Trigger::Mode
    } else {
        Trigger::Instant
    };
    let dtype = if text.contains("法术") {
        DamageType::Magical
    } else if text.contains("真实") && !text.contains("移动时受到") {
        DamageType::True
    } else {
        DamageType::Physical
    };
    let pull = ["拖拽", "牵引", "拉向"].iter().any(|s| text.contains(s));
    let radial = text.contains("周围敌人") && text.contains("弹开");
    let splash = text.contains("群体")
        || text.contains("全部")
        || text.contains("所有敌人")
        || text.contains("所有敌军")
        || text.contains("周围敌人");
    let mut targets = count("attack@max_target", count("max_target", 1));
    if text.contains("两个敌人") || text.contains("两名敌人") {
        targets = 2;
    }
    if text.contains("所有敌人") || text.contains("所有敌军") || radial {
        targets = usize::MAX;
    }
    let chain = if bb.contains_key("atk_scale_link") {
        count("max_target", 0)
    } else {
        0
    };
    if chain > 0 {
        targets = count("max_target_attack", 1);
    }
    let duration = get(
        "hit_duration",
        lv["duration"].as_f64().unwrap_or(0.0).max(0.0),
    );
    let mut mods = Vec::new();
    for key in ["atk", "def", "attack_speed", "base_attack_time"] {
        if let Some(&n) = bb.get(key) {
            let attr = Attr::from_bb_key(key)?;
            let formula = if key == "attack_speed" {
                FormulaItem::Addition
            } else {
                FormulaItem::Multiplier
            };
            mods.push((attr, formula, Fp::from_data(n)));
        }
    }
    Some(Plan {
        trigger,
        pull,
        force: get("attack@force", bb.get("force").copied().unwrap_or(0.0)),
        shift_duration: get("knockback_duration", 0.5),
        scale: get(
            "attack@atk_scale",
            bb.get("atk_scale")
                .copied()
                .unwrap_or(if next || trigger == Trigger::Mode {
                    1.0
                } else {
                    0.0
                }),
        ),
        dtype,
        targets,
        sluggish: get(
            "attack@sluggish",
            bb.get("sluggish").copied().unwrap_or(0.0),
        ),
        stun: if text.contains("撞到高台") {
            get("forcer_s_2[hit_directly].stun", 0.0)
        } else {
            get("stun", 0.0)
        },
        cold: get("cold", 0.0),
        move_slow: get("move_speed", 0.0),
        debuff_time: get("duration", duration.to_f64()),
        wall_stun: if text.contains("撞到高台") {
            get("stun", 0.0)
        } else {
            Fp::ZERO
        },
        brush_stun: get("forcer_s_2[brush].stun", 0.0),
        duration,
        interval: get("hit_interval", bb.get("interval").copied().unwrap_or(1.5)),
        end_scale: if text.contains("技能结束时") && bb.contains_key("attack@atk_scale") {
            get("atk_scale", 0.0)
        } else {
            Fp::ZERO
        },
        distance_damage: if text.contains("正比于距离") {
            get("value", 0.0).div(get("dist", 1.0))
        } else {
            Fp::ZERO
        },
        distance_life: get("duration", 0.0),
        splash,
        radial,
        dash: text.contains("往前方突进"),
        chain,
        chain_radius: get("ability_range_radius", 2.0),
        farthest: text.contains("最远"),
        times: if text.contains("2连击") { 2 } else { 1 },
        talent_probability: bb.get("talent@prob").map(|&p| Fp::from_data(p)),
        attack_talent: None,
        mods,
        magic_scale: get("atk_scale_magic", 0.0),
        // Text says 蓄力3秒; wait_duration is only one internal half wait.
        charge: if text.contains("蓄力3秒") {
            Fp::from_int(3)
        } else {
            get("wait_duration", 0.0)
        },
        distance_interval: get("dist_interval", 0.25),
        max_distance: get("max_dist", 99.0),
        cannon: text.contains("蓄水炮"),
        snow_tiles: if text.contains("积雪") {
            count("trig_cnt", 5)
        } else {
            0
        },
        snow_talent: None,
    })
}

/// [STUB ProbAdditionNextAtkTalent] A skill that explicitly enhances its
/// first talent uses the unlocked phase/potential candidate, never a fixed
/// operator-id multiplier. The source prefab's unsupported attack talent is
/// executed here only during this literal skill's ordinary attacks.
pub(crate) fn bind(
    skill: &mut crate::skill::SkillDef,
    character: &Value,
    squad: &crate::snapshot::SquadChar,
) {
    if skill
        .prefab
        .as_ref()
        .and_then(|p| p.displacement.as_ref())
        .is_some_and(|p| p.snow_tiles > 0)
    {
        let snow = (|| {
            let first = character["talents"].as_array()?.first()?;
            let cand = crate::optalent::active_candidate(
                first,
                squad.evolve_phase as i64,
                squad.level,
                squad.potential_rank,
            )?;
            let text = cand["description"].as_str()?;
            if !text.contains("积雪") || !text.contains("首个敌人离开") {
                return None;
            }
            let bb = blackboard(&cand["blackboard"]);
            Some(SnowTalent {
                damage: Fp::from_data(*bb.get("talent_magic_scale")?),
                slow: Fp::from_data(*bb.get("move_speed")?),
                max_layers: *bb.get("max_cast_cnt")? as usize,
            })
        })();
        if let Some(snow) = snow {
            let p = std::sync::Arc::make_mut(skill.prefab.as_mut().unwrap());
            std::sync::Arc::make_mut(p.displacement.as_mut().unwrap()).snow_talent = Some(snow);
        } else {
            skill.family = crate::skill::Family::Unsupported("crowd_control_snow_dependency");
            skill.refusal =
                Some("skill-produced snow requires selected snow talent operands".into());
            return;
        }
    }
    if !skill
        .prefab
        .as_ref()
        .and_then(|p| p.displacement.as_ref())
        .is_some_and(|p| p.talent_probability.is_some())
    {
        return;
    }
    let result = (|| {
        let first = character["talents"]
            .as_array()
            .and_then(|ts| ts.first())
            .ok_or("first talent table missing")?;
        let candidate = crate::optalent::active_candidate(
            first,
            squad.evolve_phase as i64,
            squad.level,
            squad.potential_rank,
        )
        .ok_or("first talent not unlocked")?;
        let text = candidate["description"]
            .as_str()
            .ok_or("first talent description missing")?;
        if !["攻击时", "攻击力提升至", "目标攻击力降低", "不可叠加"]
            .iter()
            .all(|s| text.contains(s))
        {
            return Err("enhanced first attack talent text is not supported");
        }
        // No duplicate producer: the original class is currently refused.
        // If that shared class gains a native host, its override must be
        // wired there instead of running a second literal talent here.
        if !matches!(
            crate::opcomp::route(candidate, &squad.char_id, 0, None),
            crate::opcomp::Route::Refused(_)
        ) && !crate::module_runtime_effects::talent(candidate).is_some_and(|p|matches!(p.kind,crate::equipment_talent_hosts::Kind::RuntimeNext(crate::module_runtime_effects::Kind::Fist{..}))) {
            return Err("first talent already has a producer; skill probability override needs that producer");
        }
        let bb = blackboard(&candidate["blackboard"]);
        Ok(AttackTalent {
            scale: Fp::from_data(
                *bb.get("atk_scale")
                    .ok_or("first talent atk_scale missing")?,
            ),
            target_atk: Fp::from_data(*bb.get("atk").ok_or("first talent target atk missing")?),
            duration: Fp::from_data(*bb.get("duration").ok_or("first talent duration missing")?),
        })
    })();
    match result {
        Ok(talent) => {
            let p = std::sync::Arc::make_mut(skill.prefab.as_mut().unwrap());
            std::sync::Arc::make_mut(p.displacement.as_mut().unwrap()).attack_talent = Some(talent);
        }
        Err(why) => {
            skill.family = crate::skill::Family::Unsupported("crowd_control_talent_dependency");
            skill.refusal = Some(why.into());
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn force_zero_is_an_authored_small_push_and_token_clauses_are_not_swallowed() {
        let lv = serde_json::json!({"description":"下次攻击将目标小力度推开","duration":0,"blackboard":[{"key":"force","value":0}]});
        let p = compile(&lv).unwrap();
        assert_eq!(p.force, Fp::ZERO);
        assert_eq!(p.trigger, Trigger::Next);
        let mut other = lv;
        other["description"] = serde_json::json!("被动效果：陷阱触发时推动目标");
        assert!(compile(&other).is_none());
    }
}
