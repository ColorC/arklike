//! [STUB AttachOrDetachSkill/AuraAbility/ThreePartChannelingAnimation]
//! Literal O09 clauses. Shape dispatch uses prose and selected blackboards;
//! identities remain data, and Buffs own attribute/range restoration.
use crate::{
    attributes::{Attr, FormulaItem},
    fp::Fp,
    opskill::SkillPlan,
};
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    AllyDefense,
    AllyGuard,
    EnemySpeed,
    EnemyDefense,
    Inspire,
    InspireDual,
    SleepSong,
    Rest,
    ConditionalRest,
    Camouflage,
    FastHeal,
    StackingAttack,
    StackingSpeed,
    PermanentSecond,
    FrightEnd,
    StunField,
    Magnet,
    WeightRoot,
    CostRoot,
    SwordBoundary,
    ElementBarrier,
    ElementCounter,
    HitStackEnd,
    Counter,
    Overheal,
    Teleport,
    Flight,
    Beam,
    BurstConversion,
    RandomTriple,
    ProjectileField,
    Overload,
    FoxField,
    ElementMedic,
    DedicatedChain,
    TidalGuard,
    TidalSong,
    FlagHeal,
    Cook,
    LevitateDots,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub mods: Vec<(Attr, FormulaItem, Fp)>,
    pub stop: bool,
    pub targets: usize,
    pub selected: BTreeMap<String, Fp>,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.values[k]
    }
}
pub fn compile(lv: &Value) -> Option<Result<SkillPlan, String>> {
    let source = lv["description"].as_str()?;
    let bb = crate::skill::blackboard(&lv["blackboard"]);
    let (text, _, missing) = crate::skill::render(source, &bb);
    let raw = text.as_str();
    let (kind, keys): (_, &[&str]) = if raw.contains("周围其他友方干员的防御力")
        && raw.contains("并获得抵抗")
    {
        (
            Kind::AllyGuard,
            &[
                "nian_s_3[self].atk",
                "nian_s_3[ally].def",
                "nian_s_3[ally].block_cnt",
                "one_minus_status_resistance",
            ],
        )
    } else if raw.contains("攻击范围内的所有友方单位防御力+") {
        (Kind::AllyDefense, &["atk", "def"])
    } else if raw.contains("攻击范围内所有敌人攻击速度-") {
        (Kind::EnemySpeed, &["attack_speed", "attack@max_target"])
    } else if raw.contains("攻击范围内所有敌人防御力-") && raw.contains("法术抗性-")
    {
        (Kind::EnemyDefense, &["def", "magic_resistance"])
    } else if raw.starts_with("攻击范围内所有其他友方单位获得")
        && raw.contains("攻击力与防御力的鼓舞效果") && raw.contains("自身特性效果提高至")
        && raw.contains("持续时间无限")
    {
        // [STUB AuraAbility] Both inspiration attributes and the replacement
        // trait rate are required; never accept an ATK-only fragment.
        (Kind::InspireDual, &["atk", "def", "attack@atk_to_hp_recovery_ratio"])
    } else if raw.starts_with("攻击范围内所有其他友方单位获得") && raw.ends_with("鼓舞效果")
    {
        (Kind::Inspire, &["atk"])
    } else if raw.contains("攻击范围内所有敌人全部进入沉睡") && raw.contains("特性效果提高至")
    {
        (Kind::SleepSong, &["attack@atk_to_hp_recovery_ratio"])
    } else if raw.contains("当生命低于") && raw.contains("自身停止攻击且不阻挡敌人")
    {
        (
            Kind::ConditionalRest,
            &[
                "block_cnt",
                "max_hp_ratio",
                "taunt_level",
                "hp_recovery_per_sec_by_max_hp_ratio",
            ],
        )
    } else if raw.contains("停止攻击")
        && raw.contains("每秒恢复")
        && (raw.contains("阻挡数变为0") || raw.contains("阻挡数+"))
    {
        (Kind::Rest, &["def", "hp_recovery_per_sec_by_max_hp_ratio"])
    } else if raw.contains("周围4格内的友方干员获得迷彩") {
        (Kind::Camouflage, &["max_hp", "def"])
    } else if raw.contains("攻击范围扩大，攻击间隔") && bb.len() == 1 && !raw.contains("冰凌")
    {
        (Kind::FastHeal, &["base_attack_time"])
    } else if raw.contains("每使用过一次技能额外追加攻击力") {
        (
            Kind::StackingAttack,
            &[
                "pinecn_s_2[a].atk",
                "pinecn_s_2[b].atk",
                "pinecn_s_2[c].atk",
                "pinecn_s_2[d].atk",
            ],
        )
    } else if raw.contains("每次使用时，使后续开启技能的攻击速度额外") {
        (
            Kind::StackingSpeed,
            &["atk", "attack_speed", "attack_speed_extra", "max_stack_cnt"],
        )
    } else if raw.contains("第二次及以后使用时能力加成变为最初的两倍") {
        (
            Kind::PermanentSecond,
            &[
                "atk",
                "attack_speed",
                "thorns_s_3[b].atk",
                "thorns_s_3[b].attack_speed",
                "thorns_s_3[b].duration",
            ],
        )
    } else if raw.contains("技能期间使阻挡的敌人战栗") {
        (Kind::FrightEnd, &["atk_scale", "not_combat"])
    } else if raw.contains("攻击范围内的敌人全部晕眩") {
        (Kind::StunField, &["atk_scale"])
    } else if raw.contains("强磁场模式") {
        (
            Kind::Magnet,
            &["def", "interval", "magic_atk_scale", "p_force"],
        )
    } else if raw.contains("重量最重的敌人发射束缚叉枪") {
        (
            Kind::WeightRoot,
            &["atk", "max_target", "hit_interval", "hit_duration"],
        )
    } else if raw.contains("被束缚的敌人造成") && raw.contains("逐渐消耗") {
        (
            Kind::CostRoot,
            &[
                "atk_scale",
                "max_target",
                "cost_display",
                "talr_s_2[cost].cost",
                "talr_s_2[cost].interval",
            ],
        )
    } else if bb.contains_key("sword_begin_atk_scale")
        && raw.contains("技能结束时对范围内的地面敌人")
    {
        (
            Kind::SwordBoundary,
            &["atk", "sword_begin_atk_scale", "sword_end_atk_scale"],
        )
    } else if raw.contains("清除自身的元素损伤并获得") {
        (Kind::ElementBarrier, &["max_hp", "shield_value"])
    } else if raw.contains("若技能期间受到元素损伤则攻击力") {
        (
            Kind::ElementCounter,
            &["max_hp", "atk", "atk_scale", "ep_damage_ratio", "aoe_cd"],
        )
    } else if raw.contains("每次受到攻击使自身攻击力提升") {
        (
            Kind::HitStackEnd,
            &["max_hp", "taunt_level", "atk", "max_stack_cnt", "atk_scale"],
        )
    } else if raw.contains("受到敌人普通攻击时释放尖刺") {
        (Kind::Counter, &["atk", "def", "cooldown", "max_target"])
    } else if raw.contains("超出自身生命上限的生命值可转化为屏障") {
        (
            Kind::Overheal,
            &[
                "attack@s2_atk_scale",
                "attack@hp_ratio",
                "max_hp_ratio",
                "dynamic_dec_per_sec",
            ],
        )
    } else if raw.contains("地面可达目标传送至自身位置") {
        (Kind::Teleport, &["atk_scale", "atk", "max_hp", "block_cnt"])
    } else if raw.contains("受到攻击后触发，并闪避本次物理或法术伤害") {
        (Kind::Flight, &["atk", "attack@height_offset"])
    } else if raw.contains("攻击改为锁定一个目标") {
        (
            Kind::Beam,
            &[
                "magic_resistance",
                "attack@cooldown",
                "attack@atk_scale_base",
                "attack@atk_scale_delta",
                "attack@move_speed",
                "attack@max_stack_cnt",
            ],
        )
    } else if raw.contains("若目标处于凋亡损伤爆发期间，攻击造成元素伤害") {
        (
            Kind::BurstConversion,
            &[
                "atk",
                "attack_speed",
                "attack@max_target",
                "attack@split_atk_scale",
                "attack@magic_atk_scale",
            ],
        )
    } else if raw.contains("每次攻击到敌人时自身受到") && raw.contains("三连发") {
        (
            Kind::RandomTriple,
            &["base_attack_time", "attack@atk_scale", "value"],
        )
    } else if raw.contains("使攻击范围内敌方子弹的飞行速度") {
        (
            Kind::ProjectileField,
            &["atk", "attack@max_target", "projectile_move_scale"],
        )
    } else if raw.contains("过载：攻击改为") && raw.contains("可随时主动关闭") {
        (
            Kind::Overload,
            &["atk", "base_attack_time", "attack@atk_scale_ol"],
        )
    } else if raw.contains("第二天赋效果提升至") && raw.contains("每秒回复范围内所有友方单位")
    {
        (
            Kind::FoxField,
            &["scale_delta_to_one", "attack@atk_to_hp_recovery_ratio"],
        )
    } else if raw.contains("优先治疗元素损伤最严重的目标") && raw.contains("受到的元素损伤降低")
    {
        (
            Kind::ElementMedic,
            &["base_attack_time", "ep_damage_resistance"],
        )
    } else if raw.contains("生命值上限最高的干员") && raw.contains("治疗主目标") {
        (
            Kind::DedicatedChain,
            &["atk", "base_attack_time", "attack@chain.extra_value"],
        )
    } else if raw.contains("直接转移给浊心斯卡蒂承担") {
        (
            Kind::TidalGuard,
            &[
                "max_hp",
                "attack@atk_to_hp_recovery_ratio",
                "damage_resistance",
            ],
        )
    } else if raw.contains("自身与海嗣造成的伤害可叠加") {
        (Kind::TidalSong, &["atk_scale", "atk", "hp_ratio"])
    } else if raw.contains("将军旗掷向范围内生命比例最低的干员") {
        (
            Kind::FlagHeal,
            &[
                "def",
                "atk_to_hp_recovery_ratio",
                "value",
                "sleach_s_2[cost].interval",
                "sleach_s_2[cost].cost",
            ],
        )
    } else if raw.contains("开始烹饪") && raw.contains("烹饪完成后专注于治疗") {
        (Kind::Cook, &["atk", "def", "disarm", "base_attack_time"])
    } else if raw.contains("目标浮空结束时会对周围小范围内所有敌人") {
        (
            Kind::LevitateDots,
            &[
                "max_target",
                "interval",
                "trigger_atk_scale",
                "critical_damage_scale",
                "levitate_duration",
            ],
        )
    } else {
        return None;
    };
    Some((|| {
        if !missing.is_empty()
            || keys
                .iter()
                .any(|k| bb.get(*k).is_none_or(|v| !v.is_finite()))
        {
            return Err("literal O09 operand missing".into());
        }
        let mut mods = vec![];
        for (key, a, f) in [
            ("atk", Attr::Atk, FormulaItem::Multiplier),
            ("def", Attr::Def, FormulaItem::Multiplier),
            ("max_hp", Attr::MaxHp, FormulaItem::Multiplier),
            ("attack_speed", Attr::AttackSpeed, FormulaItem::Addition),
            (
                "base_attack_time",
                Attr::BaseAttackTime,
                FormulaItem::Addition,
            ),
        ] {
            if let Some(v) = bb.get(key) {
                if !matches!(
                    kind,
                    Kind::AllyDefense | Kind::EnemySpeed | Kind::EnemyDefense | Kind::Inspire | Kind::InspireDual
                ) || key == "atk" && kind == Kind::AllyDefense
                {
                    mods.push((a, f, Fp::from_data(*v)));
                }
            }
        }
        if kind == Kind::AllyGuard {
            mods.push((
                Attr::Atk,
                FormulaItem::Multiplier,
                Fp::from_data(bb["nian_s_3[self].atk"]),
            ));
        }
        if kind == Kind::Rest {
            mods.push((
                Attr::HpRecoveryPerSecByMaxHpRatio,
                FormulaItem::Addition,
                Fp::from_data(bb["hp_recovery_per_sec_by_max_hp_ratio"]),
            ));
            mods.push(if raw.contains("阻挡数变为0") {
                (Attr::BlockCnt, FormulaItem::FinalScaler, Fp::ZERO)
            } else {
                (
                    Attr::BlockCnt,
                    FormulaItem::Addition,
                    Fp::from_data(*bb.get("block_cnt").ok_or("rest block operand missing")?),
                )
            });
        }
        if kind == Kind::ElementMedic {
            mods.retain(|(a, _, _)| *a != Attr::BaseAttackTime);
            mods.push((
                Attr::BaseAttackTime,
                FormulaItem::FinalScaler,
                Fp::from_data(bb["base_attack_time"]),
            ));
        }
        if matches!(kind, Kind::TidalSong | Kind::FlagHeal | Kind::Cook) {
            mods.retain(|(a, _, _)| !matches!(a, Attr::Atk | Attr::Def | Attr::BaseAttackTime));
        }
        let stop = matches!(
            kind,
            Kind::Rest
                | Kind::Camouflage
                | Kind::SleepSong
                | Kind::Inspire
                | Kind::InspireDual
                | Kind::FrightEnd
                | Kind::StunField
                | Kind::Magnet
                | Kind::WeightRoot
                | Kind::CostRoot
                | Kind::ElementCounter
                | Kind::Counter
                | Kind::Beam
                | Kind::FoxField
                | Kind::TidalGuard
                | Kind::TidalSong
                | Kind::FlagHeal
                | Kind::Cook
                | Kind::LevitateDots
        );
        if matches!(kind, Kind::HitStackEnd | Kind::ElementCounter) {
            mods.retain(|(a, _, _)| *a != Attr::Atk);
        }
        if kind == Kind::Teleport {
            mods.push((
                Attr::BlockCnt,
                FormulaItem::Addition,
                Fp::from_data(bb["block_cnt"]),
            ));
        }
        if kind == Kind::Beam {
            mods.push((
                Attr::MagicResistance,
                FormulaItem::Addition,
                Fp::from_data(bb["magic_resistance"]),
            ));
        }
        let targets = if kind == Kind::Overload {
            3
        } else {
            bb.get("attack@max_target").copied().unwrap_or(1.) as usize
        };
        Ok(SkillPlan {
            infinite: kind == Kind::InspireDual,
            other_lz: Some(Arc::new(Plan {
                kind,
                values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
                mods,
                stop,
                targets,
                selected: Default::default(),
            })),
            discard: (kind == Kind::Overload).then_some(vec![]),
            recover_sp_when_affecting: Some(false),
            ..Default::default()
        })
    })())
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn recognized_shape_requires_its_operands() {
        let l = serde_json::json!({"description":"攻击范围内所有敌人防御力-{-def:0%}，法术抗性-{-magic_resistance:0%}","blackboard":[]});
        assert!(compile(&l).unwrap().is_err());
        assert!(compile(&serde_json::json!({"description":"未知文字"})).is_none());
    }
}

// [STUB BattleDataConverter] Only selected candidate blackboards are copied;
// the active skill consumes these trait/talent operands through ordinary hosts.
pub(crate) fn bind(skill: &mut crate::skill::SkillDef, c: &Value, sc: &crate::snapshot::SquadChar) {
    let Some(p) = skill
        .prefab
        .as_mut()
        .and_then(|p| Arc::make_mut(p).other_lz.as_mut())
        .map(Arc::make_mut)
    else {
        return;
    };
    if let Some(t) = crate::optalent::active_candidate(
        &c["trait"],
        sc.evolve_phase as i64,
        sc.level,
        sc.potential_rank,
    ) {
        for (k, v) in crate::skill::blackboard(&t["blackboard"]) {
            p.selected.insert(k, Fp::from_data(v));
        }
    }
    for (n, t) in c["talents"].as_array().into_iter().flatten().enumerate() {
        if let Some(t) = crate::optalent::active_candidate(
            t,
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        ) {
            for (k, v) in crate::skill::blackboard(&t["blackboard"]) {
                p.selected
                    .insert(format!("talent{n}@{k}"), Fp::from_data(v));
            }
        }
    }
}
