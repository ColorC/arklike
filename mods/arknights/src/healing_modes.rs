//! [STUB ActiveBuffAbility/AuraAbility/Heal]
//! Shared literal modes. Prose selects operations; blackboards supply operands.
use crate::{
    attributes::{Attr, FormulaItem},
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub duration: Fp,
    pub infinite: bool,
    pub mods: Vec<(Attr, FormulaItem, Fp)>,
    pub pulse: Fp,
    pub heal: Fp,
    pub heal_targets: usize,
    pub element: Fp,
    pub damage: Fp,
    pub random_enemy: bool,
    pub random_ally: bool,
    pub inspire_atk: Fp,
    pub inspire_def: Fp,
    pub fixed_on_damage: Fp,
    pub vulnerability: Fp,
    pub enemy_speed: Fp,
    pub block_attacks: bool,
    pub ordinary_extra_targets: usize,
    pub emergency: Option<(Fp, Fp, u32)>,
    pub only_below_half: bool,
    pub magic_on_attack: Fp,
    pub other_heal_on_attack: Fp,
    pub second_infinite: bool,
    pub heal_burst: Option<(Fp, usize, Fp)>,
    pub bubbles: usize,
    pub bubble_resistance: Fp,
    pub bubble_heal: Fp,
    pub bubble_delay: Fp,
    pub cost: Fp,
    pub air_protect: Fp,
    pub transform: bool,
    pub self_heal: Fp,
    pub drain: Fp,
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() || bb.values().any(|v| !v.is_finite()) {
        return None;
    }
    let v = |k: &str| bb.get(k).copied().map(Fp::from_data);
    let mut p = Plan {
        duration: Fp::from_data(lv["duration"].as_f64()?),
        heal_targets: 1,
        ..Default::default()
    };
    p.infinite = p.duration <= Fp::ZERO;
    if text.contains("持续时间无限")
        && text.contains("每次可额外治疗一名单位")
        && text.contains("元素损伤")
    {
        p.mods.push((Attr::Atk, FormulaItem::Multiplier, v("atk")?));
        p.ordinary_extra_targets = 1;
        p.pulse = Fp::ONE;
        p.element = v("agoat2_s_1[aura].ep_heal_ratio")?;
        p.heal_targets = usize::MAX;
        p.infinite = true;
    } else if text.starts_with("附近所有友军每秒回复") && text.contains("受到的法术伤害")
    {
        p.pulse = Fp::ONE;
        p.heal = v("attack@heal_scale")?;
        p.heal_targets = usize::MAX;
        p.vulnerability = v("demkni_s_3.damage_scale")?;
        p.enemy_speed = v("demkni_s_3.move_speed")?;
        p.block_attacks = true;
    } else if text.contains("鼓舞效果") && text.contains("目标受到伤害时") {
        p.inspire_atk = v("attack@atk")?;
        p.inspire_def = v("attack@def")?;
        p.fixed_on_damage = v("attack@heal_value_s1")?;
        p.block_attacks = true;
    } else if text.contains("鼓舞效果")
        && text.contains("随机一名敌人")
        && text.contains("特性不再恢复生命")
    {
        p.inspire_atk = v("attack@atk")?;
        p.pulse = v("interval")?;
        p.damage = v("attack@atk_scale")?;
        p.heal = v("attack@heal_scale")?;
        p.random_enemy = true;
        p.block_attacks = true;
    } else if text.starts_with("攻击间隔大幅度缩短") && text.contains("随机回复") {
        p.pulse = v("base_attack_time")?;
        p.heal = v("attack@heal_scale")?;
        p.random_ally = true;
        p.block_attacks = true;
    } else if text.contains("每次攻击额外造成") && text.contains("一名其他友方单位")
    {
        p.mods = vec![
            (Attr::Atk, FormulaItem::Multiplier, v("atk")?),
            (Attr::Def, FormulaItem::Multiplier, v("def")?),
        ];
        p.magic_on_attack = v("attack@blemsh_s_3_extra_dmg[magic].atk_scale")?;
        p.other_heal_on_attack = v("heal_scale")?;
    } else if text.contains("仅治疗生命低于一半") && text.contains("触发3次") {
        p.mods.push((Attr::Atk, FormulaItem::Multiplier, v("atk")?));
        p.only_below_half = true;
        p.emergency = Some((v("max_hp_ratio")?, v("heal_scale")?, 3));
        p.pulse = v("skill_interval")?;
    } else if text.contains("治疗效果时") && text.contains("第二次及以后") {
        p.ordinary_extra_targets = bb.get("attack@max_target_heal_add").copied()? as usize;
        p.second_infinite = true;
        p.mods.push((Attr::Atk, FormulaItem::Multiplier, v("atk")?));
        p.heal = Fp::from_data(0.75);
        p.heal_burst = Some((
            v("atk_scale_extra")?,
            bb.get("max_target_extra").copied()? as usize,
            v("ability_range_radius")?,
        ));
        p.bubbles = 1 + bb.get("max_target_shield_add").copied()? as usize;
    } else if text.starts_with("停止攻击")
        && text.contains("天赋效果的范围扩大")
        && text.contains("每秒治疗")
    {
        p.mods
            .push((Attr::BlockCnt, FormulaItem::FinalScaler, Fp::ZERO));
        p.block_attacks = true;
        p.cost = v("value")?;
        p.pulse = Fp::ONE;
        p.heal = v("attack@heal_scale")?;
        p.heal_targets = bb.get("attack@heal_max_target").copied()? as usize;
        // The selected talent binds its shelter coefficient later.
        p.air_protect = v("talent_scale")?;
    } else if text.contains("移动至重构体位置") && text.contains("返回初始位置") {
        p.transform = true;
        p.self_heal = v("attack@heal_scale")?;
        p.drain = v("damage_per_second")?;
        p.pulse = Fp::ONE;
        p.mods = vec![
            (Attr::Atk, FormulaItem::Multiplier, v("atk")?),
            (Attr::MaxHp, FormulaItem::Addition, v("max_hp")?),
            (Attr::BlockCnt, FormulaItem::Addition, v("block_cnt")?),
            (
                Attr::BaseAttackTime,
                FormulaItem::Addition,
                v("base_attack_time")?,
            ),
        ];
    } else {
        return None;
    }
    if p.pulse < Fp::ZERO {
        return None;
    }
    Some(p)
}
