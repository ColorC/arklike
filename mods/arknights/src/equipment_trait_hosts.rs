//! [STUB UpdateAtkScaleByTraitData/PassiveBuffAbility/DamageByDistance/GlobalAuraAbility]
//! Equipped trait clauses feed existing healing, movement and damage consumers.
use crate::{
    fp::Fp,
    opcomp::TalentObjs,
    skill::{blackboard, render},
    trait_support,
};
use serde_json::{json, Value};

#[derive(Clone, Debug)]
pub enum Effect {
    Wave54Sandbox(crate::module_runtime_wave54_sandbox::Kind),
    Wave54Shadow(crate::module_runtime_wave54_shadow::Kind),
    GoalSp { ratio:Fp, penetration:Fp },
    NeuralDamage { ratio:Fp },
    BoomerangSp { count:u32, sp:Fp },
    BurstElement { element:u8, scale:Fp },
    Wave48C(crate::equipment_wave48_c::Trait),
    Wave48B(crate::equipment_wave48_b::Trait),
    BlockedMagicFragile { scale: Fp },
    Wave46(crate::equipment_wave46::Trait),
    SplashAttack {
        scale: Fp,
        count: usize,
    },
    SkillArts {
        scale: Fp,
    },
    PullDistanceArts {
        per_tile: Fp,
        interval: Fp,
    },
    DefenderCount {
        hp: Fp,
        heal: Fp,
        cap: u32,
        heal_max: Fp,
    },
}
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub parts: Vec<crate::cond::CondPart>,
    pub support: Option<trait_support::Plan>,
    pub effects: Vec<Effect>,
    /// Complete supported ordinary prefix; no resource is rebound to a base prefab.
    pub ordinary_description: Option<String>,
}
fn num(x: f64) -> String {
    format!("{x:.4}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}
fn rendered(c: &Value, key: &str) -> Option<String> {
    let (t, _, missing) = render(c[key].as_str()?, &blackboard(&c["blackboard"]));
    missing
        .is_empty()
        .then(|| t.replace('％', "%").replace("\\n", "\n"))
}
fn has(o: Option<&TalentObjs>, class: &str) -> bool {
    o.is_some_and(|o| o.comps.iter().any(|c| c.class == class))
}

/// [STUB ModifyCharacterSkillAbilityBlackboard/Heal] The ordinary Blessing
/// selector owns both attack count and healing count. Only its operands change.
pub fn support(ch: &Value, phase: i64, level: i64, potential: i64) -> Option<trait_support::Plan> {
    let c = crate::optalent::active_candidate(&ch["trait"], phase, level, potential)?;
    let bb = blackboard(&c["blackboard"]);
    let heal = *bb.get("heal_scale")?;
    if !heal.is_finite() || heal < 0.0 {
        return None;
    }
    let count = bb.get("attack@max_target").copied().unwrap_or(1.0);
    if !count.is_finite() || count < 1.0 || count.fract() != 0.0 {
        return None;
    }
    let expected = if count == 1.0 {
        format!(
            "攻击造成法术伤害，技能开启后改为治疗友方单位（治疗量相当于{}%攻击力）",
            num(heal * 100.0)
        )
    } else {
        format!(
            "攻击对{}个目标造成法术伤害，技能开启后改为治疗{}个友方单位（治疗量相当于{}%攻击力）",
            num(count),
            num(count),
            num(heal * 100.0)
        )
    };
    if crate::optalent::trait_text(ch).replace('％', "%") != expected {
        return None;
    }
    Some(trait_support::Plan {
        kind: trait_support::Kind::Blessing,
        value: Fp::from_data(heal),
        targets: count as usize,
        jump_grids: vec![],
        interval: Fp::ONE,
        ramp_seconds: Fp::ZERO,
        idle_resistance: Fp::ZERO,
    })
}

/// `ch` is the already merged actual elite/potential candidate; `phase` is the
/// selected equipment phase, retaining DISPLAY and TALENT_DATA_ONLY text.
pub fn compile(
    c: &Value,
    ch: &Value,
    phase: &Value,
    o: Option<&TalentObjs>,
    elite: i64,
    level: i64,
    potential: i64,
) -> Option<Result<Plan, String>> {
    if let Some(p)=crate::module_runtime_wave54_phoenix::trait_plan(c,phase,elite,level,potential){return Some(Ok(p));}
    if let Some(p)=crate::module_runtime_wave54_sandbox::trait_plan(c,phase,elite,level,potential){return Some(Ok(p));}
    if let Some(p)=crate::module_runtime_wave54_shadow::trait_plan(c,phase,elite,level,potential){return Some(Ok(p));}
    if let Some(p)=crate::module_runtime_wave54_goal::trait_plan(c,phase,elite,level,potential){return Some(Ok(p));}
    if let Some(p)=crate::module_runtime_wave54_modes::trait_plan(c,phase,elite,level,potential){return Some(Ok(p));}
    let b=blackboard(&c["blackboard"]);
    if b.len()==1&&b.contains_key("ep_damage_ratio")&&rendered(c,"additionalDescription")==Some(format!("造成伤害时附带相当于{}%伤害的神经损伤",num(b["ep_damage_ratio"]*100.))) {
        return Some(Ok(Plan{effects:vec![Effect::NeuralDamage{ratio:Fp::from_data(b["ep_damage_ratio"])}],..Default::default()}));
    }
    if b.len()==2&&b.get("come_back_cnt").is_some_and(|v|*v>=1.&&v.fract()==0.)&&b.contains_key("sp")&&rendered(c,"additionalDescription").is_some_and(|t|t==format!("每回收{}次回旋投射物时获得{}点技力",num(b["come_back_cnt"]),num(b["sp"]))) {
        return Some(Ok(Plan{effects:vec![Effect::BoomerangSp{count:b["come_back_cnt"]as u32,sp:Fp::from_data(b["sp"])}],..Default::default()}));
    }
    if rendered(c,"overrideDescripton").as_deref()==Some("技能发动期间阻挡数变为0，但获得迷彩") && blackboard(&c["blackboard"]).is_empty() {
        let support=crate::trait_support::compile(ch,elite,level,potential)?;
        return Some(Ok(Plan{support:Some(support),..Default::default()}));
    }
    if let Some(p)=crate::module_runtime_wave53::trait_plan(c){return Some(Ok(p));}
    if let Some(p)=crate::equipment_wave48_c::trait_plan(c){return Some(Ok(p));}
    if let Some(p)=crate::equipment_wave48_b::trait_plan(c){return Some(Ok(p));}
    if let Some(p)=crate::equipment_wave48_a::trait_plan(c){return Some(Ok(p));}
    if let Some(p)=crate::equipment_wave46::trait_plan(c){return Some(Ok(p));}
    let bb = blackboard(&c["blackboard"]);
    if bb.values().any(|v| !v.is_finite()) {
        return Some(Err("equipped trait nonfinite blackboard".into()));
    }
    if let Some(p) = support(ch, elite, level, potential) {
        if c["overrideDescripton"]
            .as_str()
            .is_some_and(|s| s.contains("技能开启后改为治疗"))
        {
            return Some(Ok(Plan {
                support: Some(p),
                ..Plan::default()
            }));
        }
    }
    let full = rendered(c, "overrideDescripton").unwrap_or_default();
    let added = rendered(c, "additionalDescription").unwrap_or_default();
    if has(o, "PassiveBuffAbility") {
        if let Some(&extend) = bb.get("ability_range_forward_extend") {
            if bb.len() == 1
                && extend > 0.0
                && extend.fract() == 0.0
                && added == format!("攻击距离+{}（不受技能攻击范围变化影响）", num(extend))
            {
                // [STUB jesca2_e_003/ON_UNIT_SWITCH_MODE/CreateBuff] A persistent
                // ADDITION is consumed by the ordinary range rebuild every mode.
                return Some(Ok(Plan {
                    parts: vec![crate::cond::CondPart::AttrWhile {
                        cond: None,
                        mods: vec![(
                            crate::attributes::Attr::AbilityRangeForwardExtend,
                            crate::attributes::FormulaItem::Addition,
                            Fp::from_data(extend),
                        )],
                    }],
                    ..Plan::default()
                }));
            }
        }
        if let (Some(&scale), Some(&count)) = (bb.get("atk_scale_e"), bb.get("cnt")) {
            if bb.len() == 4
                && count >= 1.0
                && count.fract() == 0.0
                && scale >= 0.0
                && bb.get("attack@atk_scale_2") == Some(&0.5)
                && bb.get("attack@ability_range_radius") == Some(&1.0)
                && added
                    == format!(
                        "溅射范围内有大于或等于{}个敌人时，使当次攻击力提升至{}%",
                        num(count),
                        num(scale * 100.0)
                    )
            {
                // [STUB CheckEnemyCountWhenAttackDoCast/AtkScaleUp] This is
                // attack input scaling, before DEF; all packets of this cast
                // retain the same count snapshot, including delayed projectiles.
                return Some(Ok(Plan {
                    effects: vec![Effect::SplashAttack {
                        scale: Fp::from_data(scale),
                        count: count as usize,
                    }],
                    ..Plan::default()
                }));
            }
        }
    }
    if let Some(&scale) = bb.get("atk_scale") {
        if bb.len()==1&&full==format!("技能开启时普通攻击会造成法术伤害，且攻击和受到攻击时对目标额外造成{}%攻击力的法术伤害",num(scale*100.0))&&has(o,"PassiveBuffAbility"){
            // hsgma2_e_003_tr_output: CheckCharSkillAffecting -> NORMAL +
            // ATTACK_OR_COMBAT -> ADDITION. tr_take uses NORMAL and enemy source.
            return Some(Ok(Plan{effects:vec![Effect::SkillArts{scale:Fp::from_data(scale)}],ordinary_description:Some("技能开启时普通攻击会造成法术伤害".into()),..Plan::default()}));
        }
    }
    if added == "拖拽期间敌人受到正比于距离的法术伤害" && has(o, "PassiveBuffAbility")
    {
        return Some((|| {
            if bb.len() != 3 {
                return Err("pull distance trait operands unsupported".into());
            }
            let dist = *bb.get("dist").ok_or("pull distance dist missing")?;
            let value = *bb.get("value").ok_or("pull distance value missing")?;
            let interval = *bb.get("interval").ok_or("pull distance interval missing")?;
            if dist <= 0.0 || value < 0.0 || interval <= 0.0 {
                return Err("pull distance operands invalid".into());
            }
            Ok(Plan {
                effects: vec![Effect::PullDistanceArts {
                    per_tile: Fp::from_data(value / dist),
                    interval: Fp::from_data(interval),
                }],
                ..Plan::default()
            })
        })());
    }
    if full == "能够阻挡四个敌人" && has(o, "GlobalAuraAbility") {
        return Some((|| {
            if blackboard(&phase["attributeBlackboard"]).get("block_cnt") != Some(&1.0) {
                return Err("four-block trait requires authored progression block_cnt +1".into());
            }
            let hp = *bb.get("max_hp").ok_or("defender count hp missing")?;
            let heal = *bb
                .get("heal_scale_addition")
                .ok_or("defender count heal missing")?;
            let cap = *bb
                .get("max_stack_cnt")
                .ok_or("defender count cap missing")?;
            let max = *bb
                .get("heal_scale_max_value")
                .ok_or("defender count heal max missing")?;
            if bb.len() != 5
                || bb.get("heal_scale") != Some(&1.0)
                || hp < 0.0
                || heal < 0.0
                || cap < 1.0
                || cap.fract() != 0.0
                || (max - 1.0 - heal * cap).abs() > 0.00001
            {
                return Err("defender count operands invalid".into());
            }
            let suffix = format!(
                "；场上每有一名重装干员，自身受到治疗效果和生命上限额外提升{}%，最多叠加{}层",
                num(hp * 100.0),
                num(cap)
            );
            if hp != heal
                || !phase["parts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|p| {
                        p["addOrOverrideTalentDataBundle"]["candidates"]
                            .as_array()
                            .into_iter()
                            .flatten()
                    })
                    .any(|c| {
                        rendered(c, "upgradeDescription").is_some_and(|s| s.ends_with(&suffix))
                    })
            {
                return Err("defender count full authored text missing".into());
            }
            Ok(Plan {
                effects: vec![Effect::DefenderCount {
                    hp: Fp::from_data(hp),
                    heal: Fp::from_data(heal),
                    cap: cap as u32,
                    heal_max: Fp::from_data(max),
                }],
                ordinary_description: Some("能够阻挡四个敌人".into()),
                ..Plan::default()
            })
        })());
    }
    None
}

/// The count host above owns the complete suffix. Preserve the original aura
/// resource and its upgraded BB while compiling its already-supported prefix.
pub fn ordinary_talent(c: &Value) -> Option<Value> {
    let text = rendered(c, "description").or_else(|| rendered(c, "upgradeDescription"))?;
    let (prefix, suffix) = text.split_once('；')?;
    if !prefix.starts_with("编入队伍时，所有【重装】职业干员的生命上限+")
        || !suffix.starts_with("场上每有一名重装干员，自身受到治疗效果和生命上限额外提升")
        || !suffix.ends_with("%，最多叠加3层")
    {
        return None;
    }
    let tail = suffix
        .strip_prefix("场上每有一名重装干员，自身受到治疗效果和生命上限额外提升")?
        .strip_suffix("%，最多叠加3层")?;
    let n: f64 = tail.parse().ok()?;
    if !n.is_finite() || n < 0.0 {
        return None;
    }
    let mut out = c.clone();
    out["description"] = json!(prefix);
    out["upgradeDescription"] = Value::Null;
    Some(out)
}
