//! [STUB PassiveBuffAbility/AuraAbility/EquipmentData]
//! Literal module clauses; operands are the selected equipment blackboard.
use crate::{
    attributes::{Attr, FormulaItem as F},
    cond::{Cond, CondPart},
    equipment_trait_hosts::Plan,
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
#[derive(Clone, Debug, PartialEq)]
pub enum Trait {
    SkillHp { normal: Fp, charged: Fp },
    DeployRefund { ratio: Fp },
    Front { scale: Fp },
    Trap { prob: f64, scale: Fp },
    Weak { atk: Fp, duration: Fp },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    CannonAtk { atk: Fp },
    CannonLink { force: Fp, sp: Fp, interval: Fp },
    TrapGroup { scale: Fp },
    Penetrate { value: Fp },
    PairAtk { atk: Fp },
    HostSp { value: Fp },
}
pub fn token(
    c: &Value,
    prose: &str,
    is_token: bool,
) -> Option<Vec<crate::equipment_token_hosts::Effect>> {
    let b = blackboard(&c["blackboard"]);
    let v = |k: &str| b.get(k).copied().map(f);
    let k = if is_token
        && b.len() == 1
        && b.contains_key("atk")
        && prose.contains("蓄水炮普通攻击和技能的推力增加一级")
    {
        Token::CannonAtk { atk: v("atk")? }
    } else if b.len() == 3
        && b.contains_key("base_force_level")
        && b.contains_key("interval")
        && b.contains_key("sp")
        && prose.contains("蓄水炮普通攻击和技能的推力增加一级")
    {
        Token::CannonLink {
            force: v("base_force_level")?,
            interval: v("interval")?,
            sp: v("sp")?,
        }
    } else if b.is_empty() && prose.starts_with("蓄水炮普通攻击和技能的推力增加一级")
    {
        Token::CannonLink {
            force: Fp::ONE,
            interval: Fp::from_int(2),
            sp: Fp::ONE,
        }
    } else if prose.contains("每个矿石“杀手”引爆时范围内的敌人数量大于等于2个时，伤害提升")
    {
        let value = if let Some(&s) = b.get("damage_scale") {
            s
        } else {
            let s = prose
                .split_once("伤害提升")?
                .1
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect::<String>()
                .parse::<f64>()
                .ok()?;
            1.0 + s / 100.0
        };
        Token::TrapGroup { scale: f(value) }
    } else if !is_token
        && b.len() == 1
        && b.contains_key("def_penetrate_fixed")
        && prose.contains("自身和迎宾踏垫无视目标")
    {
        Token::Penetrate {
            value: v("def_penetrate_fixed")?,
        }
    } else if is_token
        && b.len() == 1
        && b.contains_key("atk")
        && prose.contains("本体和虚影同时在场时，攻击力各+")
    {
        Token::PairAtk { atk: v("atk")? }
    } else if is_token
        && b.len() == 1
        && b.contains_key("sp_recovery_per_sec")
        && prose.contains("周围8格存在自身装置时技力回复速度+")
    {
        Token::HostSp {
            value: v("sp_recovery_per_sec")?,
        }
    } else {
        return None;
    };
    Some(vec![crate::equipment_token_hosts::Effect::Wave46(k)])
}
pub fn literal(c: &Value) -> Option<crate::equipment_runtime::Effect> {
    let b = blackboard(&c["blackboard"]);
    let t = render(c["additionalDescription"].as_str()?, &b).0;
    if b.len() == 1
        && b.get("cnt").is_some_and(|n| {
            *n >= 0.0
                && n.fract() == 0.0
                && t == format!("<支援装置>的持有上限+{}且部署费用减少", self::n(*n))
        })
    {
        Some(crate::equipment_runtime::Effect::TokenCapacity {
            extra: b["cnt"] as u32,
        })
    } else {
        None
    }
}
fn f(x: f64) -> Fp {
    Fp::from_data(x)
}
fn n(x: f64) -> String {
    format!("{x:.4}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}
#[derive(Clone, Debug)]
pub enum Kind {
    Environment { own: Fp, others: Fp, resist: Fp },
    Front { scale: Fp },
    Quiet { delay: Fp, atk: Fp, speed: Fp },
    ChargeSpeed { speed: Fp },
    Slow { speed: Fp },
    IdleHp { hp: Fp, regen: Fp },
    BehindDef { def: Fp },
    RangeSpeed { global: Fp, inside: Fp },
    RandomGroup { atk: Fp, speed: Fp },
    KillHeal { ratio: Fp },
    SleepBorn { duration: Fp },
    BornCost { cost: i64 },
    SniperSp { interval: Fp, sp: Fp, own: bool },
    KillStacks { speed: Fp, atk: Fp, cap: u32 },
    LonelySplash { single: Fp, area: Fp, radius: Fp },
}
pub fn talent(
    c: &Value,
    _o: &crate::opcomp::TalentObjs,
) -> Option<crate::equipment_talent_hosts::Plan> {
    let b = blackboard(&c["blackboard"]);
    let (t, _, m) = render(c["description"].as_str().unwrap_or(""), &b);
    if !m.is_empty() || b.values().any(|v| !v.is_finite()) {
        return None;
    }
    let base_idle = b.len() == 1
        && b.get("hp_recovery_per_sec_by_max_hp_ratio")
            .is_some_and(|v| t == format!("技能未开启时，每秒恢复{}%的最大生命", n(v * 100.0)));
    if !base_idle && !c["$equipmentResource"].is_string() && c["$equipmentDataOnly"] != true {
        return None;
    }
    let prose = c["$equipmentPhaseText"].as_str().unwrap_or(&t);
    let v = |k: &str| b.get(k).copied().map(f);
    let mut tag = "";
    let kind = if base_idle {
        Kind::IdleHp {
            hp: Fp::ZERO,
            regen: v("hp_recovery_per_sec_by_max_hp_ratio")?,
        }
    } else if t.starts_with("最近")
        && t.contains("秒内未受伤害时，攻击力+")
        && t.contains("攻击速度+")
        && b.len() == 3
    {
        Kind::Quiet {
            delay: v("delay")?,
            atk: v("atk")?,
            speed: v("attack_speed")?,
        }
    } else if b.len() == 1
        && b.get("attack_speed")
            .is_some_and(|s| t == format!("拥有已储存的攻击能量时，攻击速度+{}", n(*s)))
    {
        Kind::ChargeSpeed {
            speed: v("attack_speed")?,
        }
    } else if b.len() == 1
        && b.get("move_speed")
            .is_some_and(|s| t == format!("攻击范围内所有敌人移动速度-{}%", n(-s * 100.0)))
    {
        Kind::Slow {
            speed: v("move_speed")?,
        }
    } else if t.starts_with("技能未开启时，最大生命值提升")
        && t.contains("每秒恢复")
        && b.len() == 2
    {
        Kind::IdleHp {
            hp: v("max_hp")?,
            regen: v("hp_recovery_per_sec_by_max_hp_ratio")?,
        }
    } else if t.starts_with("在场时自身防御力+")
        && t.ends_with("自己身后的干员也能享受到相同效果")
        && b.len() == 1
    {
        Kind::BehindDef { def: v("def")? }
    } else if t.starts_with("全场友方单位攻速+")
        && t.contains("自身攻击范围内的友方单位攻速额外+")
        && b.len() == 1
    {
        let global = t
            .split_once("攻速+")?
            .1
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect::<String>()
            .parse::<f64>()
            .ok()?;
        Kind::RangeSpeed {
            global: f(global),
            inside: v("attack_speed")?,
        }
    } else if t.starts_with("攻击速度+")
        && t.contains("赋予给一名随机【卡西米尔】干员")
        && b.len() == 2
    {
        tag = "kazimierz";
        Kind::RandomGroup {
            atk: v("atk")?,
            speed: v("attack_speed")?,
        }
    } else if t.is_empty()
        && b.len() == 1
        && b.contains_key("hp_ratio")
        && prose.contains("每击杀一名敌人，回复")
    {
        Kind::KillHeal {
            ratio: v("hp_ratio")?,
        }
    } else if t.is_empty()
        && b.len() == 1
        && b.contains_key("sleep_duration")
        && prose.contains("自身这格内的所有地面敌人陷入")
    {
        Kind::SleepBorn {
            duration: v("sleep_duration")?,
        }
    } else if t.is_empty()
        && b.len() == 1
        && b.contains_key("cost")
        && prose.contains("部署其他【卡西米尔】势力干员后获得")
    {
        tag = "kazimierz";
        Kind::BornCost {
            cost: b["cost"] as i64,
        }
    } else if b.len() == 2
        && b.contains_key("interval")
        && b.contains_key("sp")
        && ((t.starts_with("在场时所有【狙击】干员的攻击回复技能每")
            && t.contains("场上存在其他【狙击】干员时自身改为每"))
            || (t.is_empty() && prose.contains("场上存在其他【狙击】干员时自身改为每")))
    {
        Kind::SniperSp {
            interval: v("interval")?,
            sp: v("sp")?,
            own: t.is_empty(),
        }
    } else if t.starts_with("每击杀一个敌人+") && t.contains("叠满后攻击力+") && b.len() == 3
    {
        Kind::KillStacks {
            speed: v("attack_speed")?,
            atk: v("atk")?,
            cap: *b.get("max_stack_cnt")? as u32,
        }
    } else if t.starts_with("若攻击目标周围没有其他敌人")
        && t.contains("反之则对其周围造成")
        && b.len() == 4
    {
        Kind::LonelySplash {
            single: v("atk_scale")?,
            area: v("atk_scale_2")?,
            radius: v("range_radius")?,
        }
    } else if b.len() == 1
        && b.get("atk_scale").is_some_and(|s| {
            t == format!(
                "攻击正前方的敌人时攻击力提升至{}%且无视其物理闪避",
                n(s * 100.0)
            )
        })
    {
        Kind::Front {
            scale: v("atk_scale")?,
        }
    } else if t.starts_with("拥有抵抗且受到来自自然环境的伤害-")
        && t.contains("攻击范围内的其他友方角色受到来自自然环境的伤害-")
        && b.len() == 3
    {
        Kind::Environment {
            own: v("damage_scale")?,
            others: v("damage_scale_aura")?,
            resist: Fp::ONE + v("one_minus_status_resistance")?,
        }
    } else {
        return None;
    };
    Some(crate::equipment_talent_hosts::Plan {
        kind: crate::equipment_talent_hosts::Kind::Wave46(kind),
        profession: String::new(),
        tag: tag.into(),
        members: Default::default(),
        skill_index: 0,
        heal_received: Fp::ONE,
        range_override: None,
    })
}
pub fn trait_plan(c: &Value) -> Option<Plan> {
    let b = blackboard(&c["blackboard"]);
    let raw = c["overrideDescripton"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| c["additionalDescription"].as_str())?;
    let (t, _, missing) = render(raw, &b);
    if !missing.is_empty() || b.values().any(|v| !v.is_finite()) {
        return None;
    }
    let t = t.replace("\\n", "\n");
    let mut p = Plan::default();
    if b.len()==1&&b.get("def").is_some_and(|v|t==format!("阻挡敌人时防御力+{}%",n(v*100.0))){p.parts.push(CondPart::AttrWhile{cond:Some(Cond::SelfBlockingAtLeast(1)),mods:vec![(Attr::Def,F::Multiplier,f(b["def"]))]});}
 else if b.len()==1&&b.get("atk_scale").is_some_and(|v|t==format!("攻击空中单位时攻击力提升至{}%",n(v*100.0))){p.parts.push(CondPart::AtkScaleVs{cond:Cond::TargetFlying,scale:f(b["atk_scale"])});}
 else if b.len()==1&&b.get("atk_scale").is_some_and(|v|t==format!("攻击正前方的敌人时攻击力提升至{}%且无视其物理闪避",n(v*100.0))){p.effects.push(crate::equipment_trait_hosts::Effect::Wave46(Trait::Front{scale:f(b["atk_scale"])}));}
 else if b.len()==2&&b.get("cnt")==Some(&2.0)&&b.get("base_force_level")==Some(&1.0)&&t=="同时攻击阻挡的所有敌人，阻挡2个及以上敌人时自身推力增加一级\n可以放置于远程位"{p.parts.push(CondPart::AttrWhile{cond:Some(Cond::SelfBlockingAtLeast(2)),mods:vec![(Attr::BaseForceLevel,F::Addition,Fp::ONE)]});p.ordinary_description=Some("同时攻击阻挡的所有敌人\n可以放置于远程位".into());}
 else if b.len()==1&&b.get("value")==Some(&0.5)&&t=="同时攻击阻挡的所有敌人\n可以放置于远程位，并返还该次部署费用的一半"{
  // [STUB return_deploy_cost] Immediate deployment refund, not withdrawal.
  p.effects.push(crate::equipment_trait_hosts::Effect::Wave46(Trait::DeployRefund{ratio:Fp::from_data(0.5)}));
  p.ordinary_description=Some("同时攻击阻挡的所有敌人\n可以放置于远程位".into());
 }
 else if b.get("def")==Some(&2.15)&&b.get("magic_resistance")==Some(&25.0)&&t=="通常时不攻击且防御力和法术抗性更大幅度提升，技能开启时保留部分效果且攻击造成群体法术伤害"{
  let def=b.iter().find(|(k,_)|k.ends_with("[buff].def"))?.1;let res=b.iter().find(|(k,_)|k.ends_with("[buff].magic_resistance"))?.1;
  p.parts.push(CondPart::AttrWhile{cond:Some(Cond::OwnerSkillActive),mods:vec![(Attr::Def,F::Multiplier,f(*def)),(Attr::MagicResistance,F::Addition,f(*res))]});
  if let Some((_,hp))=b.iter().find(|(k,_)|k.ends_with("[max_hp_buff].max_hp")){let charged=*b.iter().find(|(k,_)|k.ends_with("[max_hp_enhance_buff].max_hp"))?.1;p.effects.push(crate::equipment_trait_hosts::Effect::Wave46(Trait::SkillHp{normal:f(*hp),charged:f(charged)}));}
  // The ordinary phalanx host consumes the upgraded idle board and attack gate.
  p.ordinary_description=Some("通常时不攻击且防御力和法术抗性大幅度提升，技能开启时攻击造成群体法术伤害".into());
 }
 else if b.len()==3&&b.get("sp_recover_ratio")==Some(&-0.999)&&b.contains_key("atk")&&b.contains_key("def")&&t==format!("不阻挡敌人时无法自我回复技力，阻挡敌人时恢复技力回复速度且攻击力+{}%，防御力+{}%",n(b["atk"]*100.0),n(b["def"]*100.0)){p.parts.push(CondPart::AttrWhile{cond:Some(Cond::SelfBlockingAtLeast(1)),mods:vec![(Attr::Atk,F::Multiplier,f(b["atk"])),(Attr::Def,F::Multiplier,f(b["def"]))]});p.ordinary_description=Some("只有阻挡敌人时才能够回复技力".into());}
 else if b.len()==2&&b.contains_key("prob")&&b.contains_key("atk_scale")&&t==format!("有{}%概率部署造成{}倍伤害的陷阱",n(b["prob"]*100.0),n(b["atk_scale"]))&&(0.0..=1.0).contains(&b["prob"]){p.effects.push(crate::equipment_trait_hosts::Effect::Wave46(Trait::Trap{prob:b["prob"],scale:f(b["atk_scale"])}));}
 else if b.len()==2&&b.contains_key("atk")&&b.contains_key("duration")&&t==format!("并对目标造成{}％虚弱效果，持续{}秒",n(-b["atk"]*100.0),n(b["duration"])){p.effects.push(crate::equipment_trait_hosts::Effect::Wave46(Trait::Weak{atk:f(b["atk"]),duration:f(b["duration"])}));}
 else{return None;}
    Some(p)
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn whole_front_clause_and_operand() {
        let c = serde_json::json!({"additionalDescription":"攻击正前方的敌人时攻击力提升至105%且无视其物理闪避","blackboard":[{"key":"atk_scale","value":1.05}]});
        assert!(trait_plan(&c).is_some());
        let mut bad = c;
        bad["blackboard"][0]["value"] = serde_json::json!(1.1);
        assert!(trait_plan(&bad).is_none());
    }
}
