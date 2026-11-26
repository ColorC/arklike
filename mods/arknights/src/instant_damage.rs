//! [STUB BasicSkill/ReplacementSkill] Literal instant-damage skill effects.
//! Selected-level blackboards supply every numeric operand; prose supplies
//! trigger, target, hit count and secondary effects.
use crate::{
    attributes::{Attr, FormulaItem},
    data::DamageType,
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Immediate,
    NextAttack,
    NextHeal,
}

#[derive(Clone, Copy, Debug)]
pub enum SelfHp {
    HealRatio(Fp),
    HealFixed(Fp),
    LoseRatio(Fp),
}

#[derive(Clone, Copy, Debug)]
pub struct HitModifier {
    pub attr: Attr,
    pub item: FormulaItem,
    pub value: Fp,
    pub duration: Fp,
}

#[derive(Clone, Copy, Debug)]
pub enum Extra {
    SplashResistance { splash_scale: Fp, radius: Fp, resistance: Fp, duration: Fp },
    ConditionalErosion { extra_scale: Fp, base_ratio: Fp, extra_ratio: Fp },
    ShieldAura { shield_ratio: Fp, shield_cap: Fp, duration: Fp, element_ratio: Fp },
    BurstApoptosis { ratio: Fp },
    HealingBarrier { scale: Fp, duration: Fp, resistance: Fp },
    Ignite { scale: Fp, duration: Fp },
    ChargedCold { duration: Fp },
    Scorch { defense: Fp, duration: Fp, burn_scale: Fp },
    SplashDefense { radius: Fp, defense: Fp, duration: Fp },
    RandomBombs { count: u32, radius: Fp },
    GroundBurst { heal_ratio: Fp, stun_prob: Fp, stun: Fp },
    RootNeural { root: Fp, scale: Fp },
    BurningGround { duration: Fp, interval: Fp, penetration: Fp },
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub trigger: Trigger,
    pub scale: Fp,
    pub dtype: DamageType,
    pub times: u32,
    pub targets: usize,
    pub random_each: bool,
    pub flying_extra: Option<Fp>,
    pub critical: Option<(Fp, Fp)>,
    pub hp_extra: Option<(Fp, Fp)>,
    pub stun: Option<Fp>,
    pub stun_last_only: bool,
    pub modifiers: Vec<HitModifier>,
    pub self_hp: Option<SelfHp>,
    pub extra: Option<Extra>,
    pub special: Option<crate::instant_damage_special::Special>,
    pub remaining: Option<crate::instant_damage_remaining::Effect>,
}

impl Plan {
    fn new(trigger: Trigger, scale: Fp, dtype: DamageType) -> Self {
        Self {
            trigger,
            scale,
            dtype,
            times: 1,
            targets: 1,
            random_each: false,
            flying_extra: None,
            critical: None,
            hp_extra: None,
            stun: None,
            stun_last_only: false,
            modifiers: Vec::new(),
            self_hp: None,
            extra: None,
            special: None,
            remaining: None,
        }
    }
}

pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    if bb.values().any(|v| !v.is_finite()) || lv["durationType"].as_i64()? != 0 {
        return None;
    }
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    let value = |key: &str| bb.get(key).copied().map(Fp::from_data);
    let scale = value("atk_scale").or_else(|| value("attack@atk_scale"))?;
    let next = text.starts_with("下次攻击") || text.starts_with("下一次攻击");
    let trigger = if next { Trigger::NextAttack } else { Trigger::Immediate };
    let dtype = if text.contains("法术伤害") {
        DamageType::Magical
    } else if text.contains("真实伤害") {
        DamageType::True
    } else {
        DamageType::Physical
    };
    let mut p = Plan::new(trigger, scale, dtype);

    if let Some(effect) = crate::instant_damage_remaining::compile(lv) {
        if matches!(effect, crate::instant_damage_remaining::Effect::Barrier { next_heal: true, .. }) { p.trigger = Trigger::NextHeal; }
        p.remaining = Some(effect);
    } else if next && text.contains("命中目标周围的敌人受到一半") {
        // Assumption: an unspecified surrounding explosion covers adjacent tiles.
        p.scale = value("fk")?;
        p.extra = Some(Extra::SplashResistance { splash_scale: scale, radius: Fp::from_data(1.1), resistance: value("magic_resistance")?, duration: value("duration")? });
    } else if next && text.contains("侵蚀损伤") {
        p.extra = Some(Extra::ConditionalErosion { extra_scale: value("botany_s1_extra.atk_scale")?, base_ratio: value("ep_damage_ratio")?, extra_ratio: value("botany_s1_extra.ep_damage_ratio")? });
    } else if text.starts_with("立即获得") && text.contains("周围地面敌人") {
        p.extra = Some(Extra::ShieldAura { shield_ratio: value("shield_hp_ratio")?, shield_cap: value("shield_max_hp_ratio")?, duration: value("buff_duration")?, element_ratio: value("ep_damage_ratio")? });
    } else if text.starts_with("对一个未处于损伤爆发期间的敌人") {
        p.extra = Some(Extra::BurstApoptosis { ratio: value("ep_damage_ratio")? });
    } else if text.starts_with("下次治疗") && text.contains("屏障") {
        p.trigger = Trigger::NextHeal;
        p.extra = Some(Extra::HealingBarrier { scale, duration: value("duration")?, resistance: value("magic_resistance")? });
    } else if next && text.contains("引燃") {
        p.dtype = DamageType::Physical;
        p.extra = Some(Extra::Ignite { scale: value("burn.atk_scale")?, duration: value("burn_duration")? });
    } else if text.starts_with("对范围内所有敌人") && text.contains("寒冷") {
        p.targets = usize::MAX;
        p.extra = Some(Extra::ChargedCold { duration: value("cold")? });
    } else if next && text.contains("灼烧伤害") {
        p.extra = Some(Extra::Scorch { defense: value("def")?, duration: value("duration")?, burn_scale: value("burn.atk_scale")? });
    } else if text.starts_with("立即发射一枚火焰弹") {
        p.extra = Some(Extra::SplashDefense { radius: Fp::from_data(1.1), defense: value("def")?, duration: value("duration")? });
    } else if text.starts_with("立即对攻击范围内随机投下") {
        p.extra = Some(Extra::RandomBombs { count: value("max_cnt")?.to_f64().max(1.0) as u32, radius: Fp::from_data(1.1) });
    } else if next && text.contains("周围所有地面敌人") && text.contains("几率晕眩") {
        p.extra = Some(Extra::GroundBurst { heal_ratio: value("hp_ratio")?, stun_prob: value("buff_prob")?, stun: value("stun")? });
    } else if next && text.contains("束缚") && text.contains("神经损伤提升") {
        p.times = value("times")?.to_f64().max(1.0) as u32;
        p.extra = Some(Extra::RootNeural { root: value("unmove")?, scale: value("ep_damage_scale")? });
    } else if text.starts_with("发射燃烧榴弹") {
        p.extra = Some(Extra::BurningGround { duration: value("projectile_delay_time")?, interval: value("interval")?, penetration: value("def_penetrate_fixed")? });
    } else if next && text.contains("对空中敌人额外造成") {
        p.flying_extra = Some(value("atk_scale_to_fly")?);
    } else if text.starts_with("向周围寻找最近的敌方目标") {
        p.times = value("times")?.to_f64().max(1.0) as u32;
        p.stun = Some(value("stun")?);
        p.stun_last_only = true;
    } else if text.starts_with("立即发射一枚榴弹") {
        p.stun = Some(value("stun")?);
    } else if text.starts_with("立即投掷") && text.contains("随机攻击前方") {
        p.times = value("times")?.to_f64().max(1.0) as u32;
        p.random_each = true;
    } else if next && text.contains("并额外攻击一个敌人") {
        p.targets = 2;
    } else if next && text.contains("回复自身") && bb.contains_key("hp_ratio") {
        p.self_hp = Some(SelfHp::HealRatio(value("hp_ratio")?));
    } else if next && text.contains("额外回复自身") && bb.contains_key("value") {
        p.self_hp = Some(SelfHp::HealFixed(value("value")?));
    } else if next && text.contains("使自身流失") {
        p.self_hp = Some(SelfHp::LoseRatio(value("hp_ratio")?));
    } else if next && text.contains("移动速度") {
        p.modifiers.push(HitModifier { attr: Attr::MoveSpeed, item: FormulaItem::Multiplier, value: value("move_speed")?, duration: value("duration")? });
    } else if next && text.contains("概率变为") {
        p.critical = Some((value("peacok_s_1[crit].prob")?, value("atk_scale_fake")?));
    } else if text.contains("使命中目标的防御力") {
        p.targets = if text.contains("至多5个敌人") { 5 } else { 1 };
        p.modifiers.push(HitModifier { attr: Attr::Def, item: FormulaItem::Multiplier, value: value("def")?, duration: value("duration")? });
    } else if next && text.contains("自身生命低于") {
        p.hp_extra = Some((value("hp_ratio_double")?, value("hp_ratio_tripple")?));
    } else if let Some(special) = crate::instant_damage_special::compile(lv) {
        p.special = Some(special);
    } else {
        return None;
    }
    Some(p)
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn missing_scale_is_not_zero_damage() {
        let lv = serde_json::json!({"description":"下次攻击造成相当于攻击力{atk_scale:0%}的法术伤害，对空中敌人额外造成相当于攻击力{atk_scale_to_fly:0%}的法术伤害", "durationType":0, "blackboard":[{"key":"atk_scale_to_fly","value":0.9}]});
        assert!(super::compile(&lv).is_none());
    }

    #[test]
    fn unrelated_damage_text_is_not_partially_accepted() {
        let lv = serde_json::json!({"description":"立即造成相当于攻击力{atk_scale:0%}的物理伤害并永久改变地形", "durationType":0, "blackboard":[{"key":"atk_scale","value":2.0}]});
        assert!(super::compile(&lv).is_none());
    }
}
