//! [STUB Summon/Trap/Funnel] Literal summon and trap skill clauses.
//! Behaviour is selected by the description; identities below are asset links only.
use crate::{
    data::DamageType,
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Literal,
    /// Plain table-linked companion, without an active summon skill effect.
    Basic,
    Typewriter,
    Obelisk,
    Camera,
    Clockwork,
    #[default]
    Trap,
    AutoMine,
    Equipment,
    TacticalPoint,
    EphemeralMelee,
    Remnants,
    DroneAura,
    Arc,
    Funnel,
    MedicalDrone,
    RadianGuard,
    RadianBullets,
    LingAttack,
    LingBurst,
    LingMerge,
    Mcnist,
    Necras,
    SvashS2,
    SvashS3,
}

#[derive(Clone, Debug)]
pub struct NecrasUpgrade {
    pub atk: Fp,
    pub def: Fp,
    pub max_hp: Fp,
    pub res: Fp,
    pub block: Fp,
    pub range: Fp,
    pub heal: Fp,
    pub max: u32,
    pub repeat: u32,
    pub max_tokens: u32,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub duration: Fp,
    pub gain: u32,
    pub atk: Fp,
    pub def: Fp,
    pub res: Fp,
    pub interval: Fp,
    pub scale: Fp,
    pub dtype: DamageType,
    pub stun: Fp,
    pub sluggish: Fp,
    pub root: Fp,
    pub force: Option<Fp>,
    pub radius: Fp,
    pub trigger_radius: Fp,
    pub remote: bool,
    pub chain: bool,
    pub stone: bool,
    pub hitrate: Fp,
    pub hitrate_magical: Fp,
    pub shortened: Fp,
    pub targets: usize,
    pub penetrate: Fp,
    pub magic_fragile: Fp,
    pub grant_at_end: bool,
    pub area: bool,
    pub armor_reduction: Fp,
    pub barrier: Fp,
    pub extra_bullets: usize,
    pub range_extend: i64,
    pub attack_speed: Fp,
    pub recall_low: Fp,
    pub mode_scale: Fp,
    pub necras: Option<NecrasUpgrade>,
    pub necras_basic: Option<NecrasUpgrade>,
    pub cold: Fp,
    pub svash_cost: i64,
    pub svash_cost_per_interval: i64,
    pub deck_max_stack: u32,
    pub range: String,
}
impl Default for Plan {
    fn default() -> Self {
        Self {
            kind: Kind::RadianGuard,
            duration: Fp::ZERO,
            gain: 0,
            atk: Fp::ZERO,
            def: Fp::ZERO,
            res: Fp::ZERO,
            interval: Fp::ZERO,
            scale: Fp::ZERO,
            dtype: DamageType::Physical,
            stun: Fp::ZERO,
            sluggish: Fp::ZERO,
            root: Fp::ZERO,
            force: None,
            radius: Fp::ZERO,
            trigger_radius: Fp::ZERO,
            remote: false,
            chain: false,
            stone: false,
            hitrate: Fp::ZERO,
            hitrate_magical: Fp::ZERO,
            shortened: Fp::ZERO,
            targets: 1,
            penetrate: Fp::ZERO,
            magic_fragile: Fp::ONE,
            grant_at_end: false,
            area: false,
            armor_reduction: Fp::ZERO,
            barrier: Fp::ZERO,
            extra_bullets: 0,
            range_extend: 0,
            attack_speed: Fp::ZERO,
            recall_low: Fp::ZERO,
            mode_scale: Fp::ZERO,
            necras: None,
            necras_basic: None,
            cold: Fp::ZERO,
            svash_cost: 0,
            svash_cost_per_interval: 0,
            deck_max_stack: 0,
            range: String::new(),
        }
    }
}

impl Plan {
    pub fn infinite(&self) -> bool {
        matches!(self.kind, Kind::AutoMine | Kind::Remnants)
    }
}

/// [STUB Summon] Blackboard keys are selected from the chosen skill level,
/// including every rank/mastery. Unspecified radii use the existing 1.7-tile
/// trap splash convention; no observed trajectory or battle result is fitted.
pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    let kind = if text.contains("方尖塔") {
        Kind::Obelisk
    } else if text.contains("摄影车") {
        Kind::Camera
    } else if text.contains("发条羽兽") {
        Kind::Clockwork
    } else if text.contains("旧日残影") {
        Kind::Remnants
    } else if text.contains("埋下地雷") {
        Kind::AutoMine
    } else if text.contains("战术装备") {
        Kind::Equipment
    } else if text.contains("回收所有无人机") {
        Kind::DroneAura
    } else if text.starts_with("获得一个医疗无人机") {
        Kind::MedicalDrone
    } else if text.starts_with("被动：召唤物可部署在近战位") && text.contains("攻击速度") {
        Kind::LingAttack
    } else if text.starts_with("被动：召唤物可部署在远程位") && text.contains("两名") {
        Kind::LingBurst
    } else if text.starts_with("被动：召唤物可部署在近战位") && text.contains("合并为高级形态") {
        Kind::LingMerge
    } else if text.starts_with("被动：召唤物可部署在近战位，会持续向前方发射子弹") {
        Kind::RadianBullets
    } else if text.starts_with("被动：召唤物可部署在近战位") && text.contains("屏障") {
        Kind::RadianGuard
    } else if text.starts_with("对前方6名敌人") && text.contains("风雪之眼") {
        Kind::SvashS2
    } else if text.starts_with("攻击范围扩大并使敌人隐匿失效")
        && text.contains("风雪之眼")
    {
        Kind::SvashS3
    } else if text.starts_with("被动：最多1名悲叹的仆役变为特殊形态") {
        Kind::Necras
    } else if text.starts_with("攻击力") && text.contains("结构性原理向前方冲锋") {
        Kind::Mcnist
    } else if text.contains("浮游单元") && text.contains("整个战场") {
        Kind::Funnel
    } else if text.contains("召唤物协同攻击") {
        Kind::Arc
    } else if text.contains("被动效果")
        && (text.contains("陷阱触发")
            || text.contains("迎宾踏垫触发")
            || text.contains("遥控引爆")
            || text.contains("棋子触发"))
    {
        Kind::Trap
    } else {
        return None;
    };
    let v = |k: &str, default: f64| Fp::from_data(bb.get(k).copied().unwrap_or(default));
    let grant_at_end = text.contains("技能结束时获得一个陷阱")
        || text.contains("技能结束时获得1个召唤物");
    Some(Plan {
        kind,
        duration: Fp::from_data(lv["duration"].as_f64()?),
        gain: if grant_at_end || kind == Kind::LingBurst {
            0
        } else if text.contains("获得两枚") {
            2
        } else {
            bb.get("cnt").copied().unwrap_or(f64::from(matches!(
                kind,
                Kind::Camera | Kind::Clockwork | Kind::Trap | Kind::Arc
            ))) as u32
        },
        atk: v("atk", 0.0),
        def: v("def", 0.0),
        res: v("magic_resistance", 0.0),
        interval: if kind == Kind::SvashS3 {
            Fp::from_data(bb["svash2_s_3[cost].interval"])
        } else {
            v(
                "attack@interval",
                bb.get("interval").copied().unwrap_or(1.0),
            )
        },
        scale: if kind == Kind::SvashS3 {
            Fp::from_data(bb["bird_atk_scale"])
        } else {
            v(
                "atk_scale",
                bb.get("attack@atk_scale").copied().unwrap_or(0.0),
            )
        },
        dtype: if text.contains("法术伤害") {
            DamageType::Magical
        } else {
            DamageType::Physical
        },
        stun: v("stun", 0.0),
        sluggish: v(
            "sluggish",
            bb.get("attack@sluggish").copied().unwrap_or(0.0),
        ),
        root: if kind == Kind::LingBurst {
            Fp::from_data(bb["ling_s2_unmovable.duration"])
        } else {
            v("attack@frozen_duration", 0.0)
        },
        force: bb.get("force").map(|&n| Fp::from_data(n)),
        radius: v("projectile_range", 1.7),
        trigger_radius: if text.contains("周围所有目标") {
            v("projectile_range", 1.7)
        } else {
            Fp::from_data(0.4)
        },
        remote: text.contains("遥控引爆"),
        chain: text.contains("延迟触发"),
        stone: text.contains("棋子触发"),
        hitrate: v("damage_hitrate_physical", 0.0),
        hitrate_magical: v("damage_hitrate_magical", 0.0),
        shortened: v("base_attack_time", 0.0),
        targets: if kind == Kind::Funnel {
            1 + bb.get("attack@cnt").copied().unwrap_or(0.0) as usize
        } else if matches!(kind, Kind::Obelisk | Kind::Mcnist | Kind::SvashS3) {
            usize::MAX
        } else if kind == Kind::LingBurst {
            2
        } else if kind == Kind::SvashS2 {
            bb["max_target"] as usize
        } else {
            bb.get("attack@max_target").copied().unwrap_or(1.0).max(1.0) as usize
        },
        penetrate: v("def_penetrate_fixed", 0.0),
        magic_fragile: if kind == Kind::SvashS3 {
            Fp::from_data(bb["damage_scale"])
        } else if kind==Kind::Trap && text.contains("脆弱") {
            v("damage_scale",1.0)
        } else if text.contains("法术脆弱") {
            v("damage_scale", 1.35)
        } else {
            Fp::ONE
        },
        grant_at_end,
        area: text.contains("周围")
            || text.contains("范围内所有")
            || matches!(
                kind,
                Kind::AutoMine | Kind::Remnants | Kind::Equipment | Kind::Obelisk
            ),
        armor_reduction: if text.contains("防御力-160") {
            Fp::from_int(160)
        } else {
            Fp::ZERO
        },
        barrier: if kind == Kind::RadianGuard {
            Fp::from_data(bb["hp_ratio"])
        } else {
            Fp::ZERO
        },
        extra_bullets: if kind == Kind::RadianBullets { 2 } else { 0 },
        range_extend: if kind == Kind::RadianBullets { 2 } else { 0 },
        attack_speed: if kind == Kind::LingAttack {
            Fp::from_data(bb["attack_speed"])
        } else {
            Fp::ZERO
        },
        recall_low: if kind == Kind::LingBurst {
            Fp::from_data(bb["hp_ratio"])
        } else {
            Fp::ZERO
        },
        mode_scale: if kind == Kind::Mcnist {
            Fp::from_data(bb["attack@atk_scale"])
        } else {
            Fp::ZERO
        },
        necras: (kind == Kind::Necras).then(|| NecrasUpgrade {
            atk: Fp::from_data(bb["attack@atk"]),
            def: Fp::from_data(bb["attack@def"]),
            max_hp: Fp::from_data(bb["attack@max_hp"]),
            res: Fp::from_data(bb["attack@magic_resistance"]),
            block: Fp::from_data(bb["attack@block_cnt"]),
            range: Fp::from_data(bb["attack@ability_range_forward_extend"]),
            heal: Fp::from_data(bb["attack@hp_ratio"]),
            max: bb["attack@max_stack_cnt"] as u32,
            repeat: bb["attack@necras_s_3[attack_cnt].max_stack_cnt"] as u32,
            max_tokens: 0,
        }),
        necras_basic: None,
        cold: v("cold", 0.0),
        svash_cost: if kind == Kind::SvashS3 {
            bb["svash2_s_3[start_cost].cost"] as i64
        } else {
            bb.get("cost").copied().unwrap_or(0.0) as i64
        },
        svash_cost_per_interval: if kind == Kind::SvashS3 {
            bb["svash2_s_3[cost].cost"] as i64
        } else {
            0
        },
        deck_max_stack: bb.get("max_stack_cnt").copied().unwrap_or(0.0) as u32,
        range: lv["rangeId"].as_str().unwrap_or("").into(),
    })
}

pub(crate) fn bind(
    skill: &mut crate::skill::SkillDef,
    character: &Value,
    squad: &crate::snapshot::SquadChar,
) {
    let Some(plan) = skill
        .prefab
        .as_ref()
        .and_then(|p| p.summons.as_ref())
    else {
        return;
    };
    if plan.kind == Kind::LingBurst {
        skill.max_charge = skill.original_blackboard["value"] as u32;
    }
    if plan.kind == Kind::Necras {
        let Some(candidate) = crate::optalent::active_candidate(
            &character["talents"][0],
            squad.evolve_phase as i64,
            squad.level,
            squad.potential_rank,
        ) else {
            return;
        };
        let bb = blackboard(&candidate["blackboard"]);
        let plan = std::sync::Arc::make_mut(
            std::sync::Arc::make_mut(skill.prefab.as_mut().unwrap())
                .summons
                .as_mut()
                .unwrap(),
        );
        plan.necras_basic = Some(NecrasUpgrade {
            atk: Fp::from_data(bb["atk"]),
            def: Fp::from_data(bb["def"]),
            max_hp: Fp::from_data(bb["max_hp"]),
            res: Fp::ZERO,
            // E0's text upgrades HP/ATK/DEF only; later candidates add block.
            block: if candidate["description"].as_str().is_some_and(|s|s.contains("阻挡数")){Fp::from_data(bb["block_cnt"])}else{Fp::ZERO},
            range: Fp::ZERO,
            heal: Fp::ZERO,
            // A basic servant has the one ordinary upgraded form. The
            // special form's repeated upgrades keep the skill's own cap.
            max: 1,
            repeat: 1,
            max_tokens: bb["max_token_cnt"] as u32,
        });
    }
}

/// Token cards are resolved against the selected owner's tokenKey at runtime.
/// Accepting this prefix here only lets the ordinary input queue carry them;
/// the runtime rejects cards absent from that battle's token inventory.
pub fn is_summon_deploy_id(id: &str) -> bool {
    id.starts_with("token_")
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn text_and_board_select_complete_trap_clause() {
        let p=compile(&json!({"description":"被动效果：陷阱触发时对范围内所有目标造成{atk_scale:0%}的法术伤害，使其停顿{sluggish}秒，并延迟触发范围内的其他装置；主动效果：立即获得一个陷阱","duration":-1,"blackboard":[{"key":"atk_scale","value":3.5},{"key":"sluggish","value":5}]})).unwrap();
        assert!(p.chain);
        assert_eq!(p.scale, Fp::from_data(3.5));
        assert_eq!(p.sluggish, Fp::from_int(5));
        assert_eq!(p.gain, 1);
    }
}
