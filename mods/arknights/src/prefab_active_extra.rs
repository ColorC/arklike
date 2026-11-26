//! [STUB ActiveBuffAbility] Compound text clauses, selected without identities.
use crate::{
    data::DamageType,
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ElementVolley,
    RootBleed,
    MagicShield,
    AllyBurst,
    Hitrate,
    Devices,
    Relay,
    Landing,
    SacrificeShield,
    ChanceDouble,
    StackUndead,
    BlockSlow,
    BlockBurn,
    FixedPen,
    TalentVolley,
    Splash,
    SplashBurst,
    HealDouble,
    MedicAura,
    ChainHeal,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub talents: Vec<BTreeMap<String, Fp>>,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.values.get(k).copied().unwrap_or(Fp::ZERO)
    }
    pub fn t(&self, n: usize, k: &str) -> Fp {
        self.talents
            .get(n)
            .and_then(|t| t.get(k))
            .copied()
            .unwrap_or(Fp::ZERO)
    }
    pub fn heals(&self) -> bool {
        matches!(
            self.kind,
            Kind::ElementVolley | Kind::HealDouble | Kind::MedicAura | Kind::ChainHeal
        )
    }
    pub fn token(&self) -> bool {
        matches!(self.kind, Kind::Devices | Kind::Relay)
    }
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let b = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &b);
    if !missing.is_empty() {
        return None;
    }
    let (kind, keys): (Kind, &[&str]) = if text.contains("治疗变为")
        && text.contains("5连发")
        && text.contains("第二天赋")
    {
        (Kind::ElementVolley, &["attack@heal_scale", "talent_scale"])
    } else if text.contains("每次攻击令目标束缚") && text.contains("天赋的伤害倍率翻倍")
    {
        (
            Kind::RootBleed,
            &[
                "atk",
                "base_attack_time",
                "attack@frozen_duration",
                "talent_scale",
            ],
        )
    } else if text.contains("抵消下一次受到的法术伤害") {
        (Kind::MagicShield, &["damage_scale", "fake"])
    } else if text.contains("其他干员处施加一次音爆") {
        (
            Kind::AllyBurst,
            &["atk", "attack@aoe_atk_scale", "attack@range_radius"],
        )
    } else if text.contains("地面敌人物理与法术命中率") && text.contains("闪避时回复")
    {
        (
            Kind::Hitrate,
            &[
                "atk",
                "base_attack_time",
                "taunt_level",
                "attack@hp_ratio",
                "attack@damage_hitrate_physical",
                "attack@damage_hitrate_magical",
            ],
        )
    } else if text.contains("技能结束后获得") && text.contains("支援装置") {
        (Kind::Devices, &["atk", "attack_speed", "multi", "cnt"])
    } else if text.contains("“中继器”持续时间变为无限") {
        (Kind::Relay, &["atk"])
    } else if text.contains("结束浮空落地时") {
        (
            Kind::Landing,
            &["atk", "attack@atk_scale_when_fly_finish", "attack@duration"],
        )
    } else if text.contains("立即流失") && text.contains("获得一层护盾") {
        (Kind::SacrificeShield, &["atk", "def", "hp_ratio"])
    } else if text.contains("每次攻击有20%概率变成二连击") {
        (Kind::ChanceDouble, &["atk", "attack@prob1"])
    } else if text.contains("切换目标后层数清零") && text.contains("始终不会低于1") {
        (
            Kind::StackUndead,
            &["atk", "atk_each_stack", "max_atk_stack_cnt"],
        )
    } else if text.contains("第二天赋的效果提升至") && text.starts_with("防御力") {
        (Kind::BlockSlow, &["def", "talent_mult"])
    } else if text.contains("每秒对自身阻挡的敌人") {
        (Kind::BlockBurn, &["def", "block_cnt", "atk_scale"])
    } else if text.contains("无视攻击目标100防御力") {
        (
            Kind::FixedPen,
            &["atk", "attack_speed", "def_penetrate_fixed"],
        )
    } else if text.contains("第一天赋的触发概率提高至") && text.contains("额外造成1次伤害")
    {
        (
            Kind::TalentVolley,
            &[
                "attack@max_target",
                "attack@times",
                "talent@prob",
                "attack@atk_scale_extra",
                "attack@hp_ratio",
            ],
        )
    } else if text.contains("立即对攻击范围内的所有敌人") && text.contains("溅射范围")
    {
        (
            Kind::SplashBurst,
            &[
                "attack_speed",
                "atk_scale_aoe",
                "attack@max_target",
                "attack@projectile_range",
            ],
        )
    } else if text.starts_with("自身攻击速度") && text.contains("溅射范围扩大") {
        (Kind::Splash, &["attack_speed", "attack@projectile_range"])
    } else if text.contains("每次治疗有") && text.contains("概率额外治疗一次") {
        (Kind::HealDouble, &["atk", "attack@prob"])
    } else if text.contains("所有医疗干员攻击力") {
        (Kind::MedicAura, &["attack@atk", "attack@max_target"])
    } else if text.contains("额外治疗一次目标或目标相邻1个友方单位") {
        (
            Kind::ChainHeal,
            &[
                "atk",
                "attack@max_target",
                "attack@addition_heal_scale",
                "heal_scale",
                "hp_ratio",
            ],
        )
    } else {
        return None;
    };
    if keys.iter().any(|k| !b.contains_key(*k)) || b.values().any(|v| !v.is_finite()) {
        return None;
    }
    Some(Plan {
        kind,
        values: b.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
        talents: vec![],
    })
}
pub(crate) fn bind(skill: &mut crate::skill::SkillDef, c: &Value, sc: &crate::snapshot::SquadChar) {
    let Some(p) = skill
        .prefab
        .as_mut()
        .and_then(|p| std::sync::Arc::make_mut(p).active_buff_text.as_mut())
    else {
        return;
    };
    let p = std::sync::Arc::make_mut(p);
    // [STUB Phalanx] The profession text explicitly makes skill attacks area magic.
    if crate::optalent::trait_text(c).contains("技能开启时攻击造成群体法术伤害") {
        p.all_targets=true;p.attack.dtype=Some(crate::data::DamageType::Magical);
    }
    if let Some(mode) = crate::opprefab::skill_mode(&sc.char_id, sc.skill_index) {
        p.attack.dtype = mode.dtype();
        // [STUB AbstractBasicAttack] A skill mode with no target limit hits
        // every eligible unit in its authored range (phalanx caster attacks).
        if mode.limit_target_num==0 && mode.limited_to_block_cnt!=1 {p.all_targets=true;}
    }
    if let Some(clauses)=p.clauses.as_mut() {
        if let Some(trait_cand)=crate::optalent::active_candidate(&c["trait"],sc.evolve_phase as i64,sc.level,sc.potential_rank) {
            let bb=blackboard(&trait_cand["blackboard"]);
            for (from,to) in [("ep_heal_ratio","ep_heal_ratio"),("init_atk_scale","drone_init"),("delta_atk_scale","drone_delta"),("max_atk_scale","drone_max")] {if let Some(&v)=bb.get(from){clauses.values.insert(to.into(),Fp::from_data(v));}}
        }
        clauses.talents=c["talents"].as_array().into_iter().flatten().filter_map(|t|crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank)).map(|t|blackboard(&t["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect()).collect();
    }
    let Some(e) = p.extra.as_mut() else {
        return;
    };
    e.talents = c["talents"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            crate::optalent::active_candidate(
                t,
                sc.evolve_phase as i64,
                sc.level,
                sc.potential_rank,
            )
            .map(|v| {
                blackboard(&v["blackboard"])
                    .into_iter()
                    .map(|(k, v)| (k, Fp::from_data(v)))
                    .collect()
            })
            .unwrap_or_default()
        })
        .collect();
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn missing_required_operand_refuses() {
        let l =
            serde_json::json!({"description":"攻击力+10%，无视攻击目标100防御力","blackboard":[]});
        assert!(super::compile(&l).is_none());
    }
}
