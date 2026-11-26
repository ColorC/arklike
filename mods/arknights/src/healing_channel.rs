//! [STUB Heal/BuffDuringCastingFixed/ThreePartChannelingAnimation]
//! Channelled healing, cooking and flagbearer DP, expressed in table operands.
use crate::{
    attributes::{Attr, FormulaItem},
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Plan {
    pub duration: Fp,
    pub interval: Fp,
    pub scale: Fp,
    pub targets: usize,
    pub operators_only: bool,
    pub end_scale: Fp,
    pub end_targets: usize,
    pub random_buff: Vec<(Attr, FormulaItem, Fp)>,
    pub buff_duration: Fp,
    pub cost_total: Fp,
    pub same_direction_speed: Fp,
    pub magic: Fp,
    pub magic_recipients: Vec<String>,
    pub zero_block: bool,
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    let value = |k: &str| bb.get(k).copied().map(Fp::from_data);
    let cooking = text.starts_with("开始烹饪");
    let flag =
        text.starts_with("停止攻击") && text.contains("部署费用") && text.contains("每秒治疗");
    // A scaled talent and its expanded footprint must be implemented together.
    if !(cooking || flag) || text.contains("天赋效果") {
        return None;
    }
    let duration = Fp::from_data(lv["duration"].as_f64()?);
    if duration <= Fp::ZERO {
        return None;
    }
    let mut p = Plan {
        duration,
        interval: Fp::ONE,
        scale: Fp::ZERO,
        targets: usize::MAX,
        operators_only: text.contains("友方干员"),
        end_scale: Fp::ZERO,
        end_targets: usize::MAX,
        random_buff: vec![],
        buff_duration: Fp::ZERO,
        cost_total: Fp::ZERO,
        same_direction_speed: Fp::ZERO,
        magic: Fp::ZERO,
        magic_recipients: vec![],
        zero_block: flag,
    };
    if cooking {
        p.end_scale = value("heal_scale")?;
        if text.contains("随机获得下列一项增益") {
            p.end_targets = 1;
            p.buff_duration = value("up_duration")?;
            p.random_buff = vec![
                (Attr::Atk, FormulaItem::Multiplier, value("atk")?),
                (
                    Attr::AttackSpeed,
                    FormulaItem::Addition,
                    value("attack_speed")?,
                ),
                (Attr::MaxHp, FormulaItem::Multiplier, value("max_hp")?),
            ];
        } else {
            p.scale = value("tick_heal_scale")?;
            p.magic = value("magic_sp")?;
            // [STUB sensi_s_2[recover_magic]] The native template selects
            // its named character, then ModifySp writes the ordinary SP bar.
            let operands: Value =
                serde_json::from_str(crate::rule_data_str!("healing_skill_operands.json")).ok()?;
            p.magic_recipients = operands["sensi_s_2[recover_magic]"]["character_keys"]
                .as_array()?
                .iter()
                .map(|v| v.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()?;
            if p.magic_recipients.is_empty() {
                return None;
            }
        }
    } else {
        p.scale = value("attack@heal_scale")?;
        p.cost_total = value("value")?;
        if text.contains("一名友方单位") {
            p.targets = 1;
        }
        if text.contains("部署方向") {
            p.same_direction_speed = value("attack@attack_speed")?;
        }
    }
    Some(p)
}
