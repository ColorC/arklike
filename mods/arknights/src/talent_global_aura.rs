//! [STUB GlobalAuraAbility] Literal global talent clauses from text and boards.
use crate::{
    attributes::{Attr, FormulaItem},
    fp::Fp,
    opcomp::TalentObjs,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    SourceRegen,
    Healthy,
    GroupGuard,
    GroupEvade,
    GroupStats,
    Flying,
    SeaSpeed,
    Reflect,
    RelativeHp,
    LowHpToken,
    Inspire,
    HealScale,
    MeleeBlock,
    SarkazGuard,
    AttackSp,
    PeriodicAttackSp,
    SpareAmmo,
    AmmoAttack,
    AmmoCount,
    CasterDeploy,
    EnemyBurst,
    SlowStacks,
    Dagda,
    TokenFinish,
    KillStats,
    RangeSkillSp,
    Palsy,
    RangedProtect,
    MechanicalToken,
    DevicePen,
    Relay,
    Notes,
    FeverHurt,
    FeverTime,
    FeverControl,
    TokenBurst,
    TokenSpawnBurst,
    FirstDragon,
    Robot,
    SleepAura,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub bb: BTreeMap<String, Fp>,
    pub tags: Vec<String>,
    pub mods: Vec<(Attr, FormulaItem, Fp)>,
    pub profession: String,
    pub melee: bool,
    pub text: String,
    pub candidate: Value,
    pub enabled: bool,
    pub required_skill: Option<usize>,
    pub fever: Option<(Fp, Fp)>,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.bb[k]
    }
}
pub fn compile(c: &Value, o: &TalentObjs) -> Option<Plan> {
    let raw = blackboard(&c["blackboard"]);
    let (text, _, missing) = render(c["description"].as_str().unwrap_or(""), &raw);
    if !missing.is_empty() || raw.values().any(|v| !v.is_finite()) {
        return None;
    }
    if !o.comps.iter().any(|c| c.class == "GlobalAuraAbility")
        && !(text.contains("自身医疗效果提高")
            && o.comps.iter().any(|c| c.class == "PassiveBuffAbility"))
    {
        return None;
    }
    let tags = o
        .comps
        .iter()
        .filter(|c| c.class == "FilterGroupTagTargetValidator")
        .flat_map(|c| {
            c.opts
                .get("_tags")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect::<Vec<_>>();
    let template = o
        .comps
        .iter()
        .flat_map(|c| c.buffs.values().flatten())
        .map(|b| b.template.as_str())
        .collect::<Vec<_>>();
    let kind = if template.contains(&"necras_t_3") {
        Kind::TokenSpawnBurst
    } else if template.contains(&"necras_t_4") {
        Kind::FirstDragon
    } else if text.contains("Mon3tr在被击倒后") {
        Kind::TokenBurst
    } else if text.contains("支援机械") && text.contains("再部署时间") {
        Kind::Robot
    } else if text.contains("自身可以攻击") && text.contains("沉睡") {
        Kind::SleepAura
    } else if text.contains("受击回复的技能在干员攻击时") {
        Kind::AttackSp
    } else if text.contains("攻击回复技能每") {
        Kind::PeriodicAttackSp
    } else if text.contains("概率不消耗对应弹药") {
        Kind::SpareAmmo
    } else if text.contains("携带弹药类技能的干员攻击力") {
        Kind::AmmoAttack
    } else if text.contains("弹药上限") && text.contains("每有一个") {
        Kind::AmmoCount
    } else if text.contains("首次部署后立即获得") {
        Kind::CasterDeploy
    } else if text.contains("灼燃损伤") && text.contains("爆发开始") {
        Kind::EnemyBurst
    } else if text.contains("自身的攻击速度+1，最多叠加") {
        Kind::SlowStacks
    } else if text.contains("格拉斯哥帮") {
        Kind::Dagda
    } else if text.contains("召唤物被击倒/吸收/回收") {
        Kind::TokenFinish
    } else if text.contains("每次击倒一名敌人") && text.contains("其他【深海猎人】")
    {
        Kind::KillStats
    } else if text.contains("攻击范围内的干员开启技能时") {
        Kind::RangeSkillSp
    } else if text.contains("场上敌人触发") && text.contains("麻痹") {
        Kind::Palsy
    } else if text.contains("远程敌人出现后") {
        Kind::RangedProtect
    } else if text.contains("发条羽兽和衡沙") {
        Kind::MechanicalToken
    } else if text.contains("支援装置") && text.contains("无视") {
        Kind::DevicePen
    } else if text.contains("中继器") && text.contains("攻击方向") {
        Kind::Relay
    } else if text.contains("音符") && text.contains("追踪敌人") {
        Kind::Notes
    } else if text.contains("自身受到一次伤害或损伤") {
        Kind::FeverHurt
    } else if text.contains("在场时每秒使") && text.contains("Fever") {
        Kind::FeverTime
    } else if text.contains("恐惧") && text.contains("Fever") {
        Kind::FeverControl
    } else if text.contains("调香师攻击力") {
        Kind::SourceRegen
    } else if text.contains("医疗效果提高") {
        Kind::HealScale
    } else if text.contains("阻挡数大于等于3") {
        Kind::MeleeBlock
    } else if text.contains("萨卡兹") && text.contains("伤害降低") {
        Kind::SarkazGuard
    } else if text.contains("所有【近卫】干员的攻击力") {
        Kind::GroupStats
    } else if text.contains("精力充沛") && !tags.is_empty() {
        Kind::Healthy
    } else if text.contains("深海猎人") && text.contains("海怪") && text.contains("每秒回复")
    {
        Kind::GroupGuard
    } else if text.contains("物理闪避") && !tags.is_empty() {
        Kind::GroupEvade
    } else if text.contains("起飞") && raw.contains_key("hp_recovery_per_sec_by_max_hp_ratio") {
        Kind::Flying
    } else if text.contains("场上有") && text.contains("海怪") && text.contains("翻倍") {
        Kind::SeaSpeed
    } else if text.contains("反弹相当于") {
        Kind::Reflect
    } else if text.contains("攻击生命比例不高于自身") {
        Kind::RelativeHp
    } else if text.contains("自身和召唤物攻击生命低于") {
        Kind::LowHpToken
    } else if text.contains("召唤物获得相当于其自身") && text.contains("鼓舞") {
        Kind::Inspire
    } else {
        return None;
    };
    let keys: &[&str] = match kind {
        Kind::SourceRegen => &["atk_to_hp_recovery_ratio"],
        Kind::Flying | Kind::GroupGuard => &["hp_recovery_per_sec_by_max_hp_ratio"],
        Kind::Healthy => {
            if raw.contains_key("hp_ratio") {
                &["hp_ratio", "attack_speed"]
            } else {
                &["peak_performance.hp_ratio", "peak_performance.atk"]
            }
        }
        Kind::GroupEvade => &["prob"],
        Kind::SeaSpeed => &["attack_speed"],
        Kind::Reflect => &["taunt_level", "atk_scale"],
        Kind::RelativeHp => &["talent_atk_scale"],
        Kind::LowHpToken => &["hp_ratio", "damage_scale"],
        Kind::Inspire => &["atk", "def", "max_hp"],
        Kind::HealScale => &["heal_scale"],
        Kind::MeleeBlock => &["attack_speed", "def"],
        Kind::SarkazGuard => &["damage_resistance"],
        Kind::GroupStats => &["atk"],
        Kind::AttackSp => &["sp"],
        Kind::PeriodicAttackSp => &["sp", "interval"],
        Kind::SpareAmmo => &["spareshot_chen.prob", "prob"],
        Kind::AmmoAttack => &["atk", "mult"],
        Kind::AmmoCount => &["add_count", "add_count_max_stack"],
        Kind::CasterDeploy => &["lava2_t_1[ally].sp", "lava2_t_1[self].sp"],
        Kind::EnemyBurst => &["ep_damage_scale", "hp_ratio"],
        Kind::SlowStacks => &["attack_speed", "max_stack_cnt"],
        Kind::Dagda => &["prob", "atk_scale", "atk_up_each_time", "atk_up_max_value"],
        Kind::TokenFinish => &["sp", "atk", "max_stack_cnt"],
        Kind::KillStats => &["atk", "max_hp", "max_stack_cnt"],
        Kind::RangeSkillSp => &["sp", "attack_speed", "duration"],
        Kind::Palsy => &["atk_scale", "prob"],
        Kind::RangedProtect => &[
            "nasti_t2[res].damage_resistance",
            "nasti_t2[res_plus].damage_resistance",
            "nasti_t2[add_sp].interval",
        ],
        Kind::MechanicalToken => &["cnt", "damage_scale"],
        Kind::DevicePen => &["cnt", "def_penetrate_fixed_bb"],
        Kind::Relay => {
            if text.contains("自身攻击力") {
                &["cnt", "atk"]
            } else {
                &["cnt"]
            }
        }
        Kind::Notes => &[
            "delay",
            "def_penetrate_ratio",
            "magic_resist_penetrate_ratio",
            "max_cnt",
        ],
        Kind::FeverHurt => &["cnt", "max_hp"],
        Kind::FeverTime => {
            if text.contains("攻击力") {
                &["cnt", "interval", "atk"]
            } else {
                &["cnt", "interval"]
            }
        }
        Kind::FeverControl => &["cnt", "damage_scale"],
        Kind::FirstDragon => &[
            "atk",
            "def",
            "max_hp",
            "magic_resistance",
            "base_attack_time",
            "block_cnt",
        ],
        Kind::Robot => &["respawn_time", "atk", "def"],
        Kind::SleepAura => &["extra_atk_scale", "damage_atk_scale"],
        _ => &[],
    };
    if keys.iter().any(|k| !raw.contains_key(*k)) {
        return None;
    }
    let bb = raw
        .into_iter()
        .map(|(k, v)| (k, Fp::from_data(v)))
        .collect::<BTreeMap<_, _>>();
    let mut mods = vec![];
    // Text names percentage attack/HP, flat attack speed, and either flat or percentage defence.
    for (k, a, f) in [
        ("atk", Attr::Atk, FormulaItem::Multiplier),
        ("def", Attr::Def, FormulaItem::Multiplier),
        ("max_hp", Attr::MaxHp, FormulaItem::Multiplier),
        ("attack_speed", Attr::AttackSpeed, FormulaItem::Addition),
    ] {
        if let Some(&v) = bb.get(k) {
            mods.push((a, f, v));
        }
    }
    let profession = if text.contains("近卫") {
        "WARRIOR"
    } else {
        ""
    }
    .into();
    let melee = text.contains("近战位");
    let required_skill = o
        .comps
        .iter()
        .filter_map(|c| c.opts.get("_checkValidBySkillIndex"))
        .filter_map(|v| v.as_array())
        .flatten()
        .find_map(|v| v.as_u64().map(|x| x as usize));
    Some(Plan {
        kind,
        bb,
        tags,
        mods,
        profession,
        melee,
        text,
        candidate: c.clone(),
        enabled: true,
        required_skill,
        fever: None,
    })
}

/// [STUB GlobalAuraAbility] Bind authored token/skill data, including hidden skill talent clauses.
pub fn bind(
    p: &mut Plan,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
    d: &crate::data::GameData,
) -> Result<(), String> {
    if matches!(
        p.kind,
        Kind::FeverHurt | Kind::FeverTime | Kind::FeverControl
    ) {
        let raw=d.read_table("excel/gamedata_const.json")?;
        let f = &raw["feverGameData"];
        p.fever = Some((
            Fp::from_data(f["feverNeed"].as_f64().ok_or("Fever threshold missing")?),
            Fp::from_data(
                f["feverDuration"]
                    .as_f64()
                    .ok_or("Fever duration missing")?,
            ),
        ));
    }
    if let Some(sk) = c["skills"][sc.skill_index]["skillId"].as_str() {
        let lv = &d.skill_table[sk]["levels"][sc.main_skill_lvl - 1];
        p.bb.extend(
            blackboard(&lv["blackboard"])
                .into_iter()
                .map(|(k, v)| (format!("skill@{k}"), Fp::from_data(v))),
        );
    }
    p.enabled = p.required_skill.is_none_or(|i| i == sc.skill_index);
    if matches!(p.kind, Kind::TokenSpawnBurst) {
        let sk = c["skills"][0]["skillId"]
            .as_str()
            .ok_or("spawn-burst skill link missing")?;
        let lv = &d.skill_table[sk]["levels"][sc.main_skill_lvl - 1];
        p.bb.extend(
            blackboard(&lv["blackboard"])
                .into_iter()
                .map(|(k, v)| (k, Fp::from_data(v))),
        );
    }
    if p.kind == Kind::TokenBurst {
        let token = c["displayTokenDict"]
            .as_object()
            .and_then(|x| x.keys().next())
            .ok_or("death-burst token link missing")?;
        for t in d.character_table[token]["talents"]
            .as_array()
            .into_iter()
            .flatten()
        {
            if let Some(t) = crate::optalent::active_candidate(
                t,
                sc.evolve_phase as i64,
                sc.level,
                sc.potential_rank,
            ) {
                p.bb.extend(
                    blackboard(&t["blackboard"])
                        .into_iter()
                        .map(|(k, v)| (k, Fp::from_data(v))),
                );
            }
        }
        if !p.bb.contains_key("stun") || !p.bb.contains_key("value") {
            return Err("death-burst token numbers missing".into());
        }
    }
    if matches!(
        p.kind,
        Kind::MechanicalToken | Kind::DevicePen | Kind::Relay
    ) {
        let mut spec = crate::talent_passive_tokens::Spec {
            candidate: p.candidate.clone(),
            refresh: false,
            bound: None,
        };
        crate::talent_passive_tokens::bind(&mut spec, d, c, sc)?;
        let profile = spec.bound.unwrap();
        p.bb.extend(profile.board);
    }
    Ok(())
}
pub(crate) fn token_spec(c: &Value, o: &TalentObjs) -> Option<crate::talent_passive_tokens::Spec> {
    matches!(
        compile(c, o)?.kind,
        Kind::MechanicalToken | Kind::DevicePen | Kind::Relay
    )
    .then(|| crate::talent_passive_tokens::Spec {
        candidate: c.clone(),
        refresh: false,
        bound: None,
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn missing_numbers_and_unrecognized_text_do_not_claim_a_talent() {
        let o = crate::opcomp::data().ops["char_181_flower"]["1"].clone();
        assert!(compile(
            &serde_json::json!({"description":"调香师攻击力","blackboard":[]}),
            &o
        )
        .is_none());
        assert!(compile(
            &serde_json::json!({"description":"没有已实现的条款","blackboard":[]}),
            &o
        )
        .is_none());
    }
}
