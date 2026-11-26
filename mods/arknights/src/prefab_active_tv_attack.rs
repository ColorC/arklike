//! [STUB ActiveBuffAbility] Literal random-hit, elemental, drain and steal clauses.
//! Selected-level prose chooses shared effects; identities only bind authored assets.
use crate::{fp::Fp, skill::{blackboard, render}};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { RandomPower, ElementalPair, Drain, Takeoff, Sleep, RandomEffects, LonePower, LifeLoss, Steal }
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub talent_atk: Fp,
    pub attacks_sleep: bool,
}
impl Plan { pub fn v(&self, key: &str) -> Fp { self.values[key] } }

pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() || bb.values().any(|v| !v.is_finite()) { return None; }
    if !text.replace("\\n","\n").split(['，','；','。','\n']).all(|clause| {
        let c=clause.trim();
        c.is_empty() || c.starts_with("攻击力+") || c.starts_with("防御力+")
            || c.starts_with("阻挡数+") || c.starts_with("攻击速度+")
            || c=="攻击间隔大幅度缩短" || c=="随机攻击范围内的目标"
            || c.starts_with("每次攻击有") || c=="额外攻击一名目标"
            || c.starts_with("每次攻击附带") && c.ends_with("攻击力的凋亡损伤")
            || c=="伤害类型变为法术" || c.starts_with("每次攻击恢复相当于造成伤害")
            || c=="立刻起飞" || c=="攻击范围扩大"
            || c.starts_with("当次攻击力提升至") || c=="当次攻击造成群体伤害"
            || c=="每次攻击额外攻击2个目标" || c.starts_with("仅攻击到一个敌人时对其造成相当于攻击力")
            || c.starts_with("每次攻击到敌人时使自身流失")
            || c=="同时攻击阻挡的所有敌人" || c.starts_with("并偷取目标")
            || c.starts_with("持续至技能结束或") && c.ends_with("离场）")
    }) {return None;}
    let (kind, keys): (Kind, &[&str]) =
        if text.contains("随机攻击范围内的目标") && text.contains("概率攻击力提升至") {
            (Kind::RandomPower, &["base_attack_time", "prob", "atk_scale"])
        } else if text.contains("额外攻击一名目标") && text.contains("凋亡损伤") {
            (Kind::ElementalPair, &["attack_speed", "attack@ep_damage_ratio"])
        } else if text.contains("每次攻击恢复相当于造成伤害") {
            (Kind::Drain, &["atk", "heal_scale"])
        } else if text.starts_with("立刻起飞") && text.contains("攻击范围扩大") && !text.contains("额外") {
            (Kind::Takeoff, &["atk", "attack@height_offset"])
        } else if text.contains("概率使目标沉睡") {
            (Kind::Sleep, &["atk", "attack@prob", "attack@sleep"])
        } else if text.contains("概率随机触发下列效果之一") && text.contains("当次攻击造成群体伤害") {
            (Kind::RandomEffects, &["attack@tomimi_s_2.prob", "attack@tomimi_s_2.stun", "attack@tomimi_s_2.atk_scale"])
        } else if text.contains("仅攻击到一个敌人时") && text.contains("每次攻击额外攻击2个目标") {
            (Kind::LonePower, &["attack_speed", "attack@s2c.atk_scale", "attack@s2n.max_target"])
        } else if text.starts_with("伤害类型变为法术") && text.contains("每次攻击到敌人时使自身流失") {
            (Kind::LifeLoss, &["attack_speed", "hp_ratio"])
        } else if text.contains("偷取目标") && text.contains("攻击速度") && text.contains("二连击") {
            (Kind::Steal, &["atk", "def", "block_cnt", "attack@prob_twice", "attack@atk_scale_twice", "attack@steal_atk_speed", "attack@steal_atk_speed_max"])
        } else { return None; };
    if keys.iter().any(|key| !bb.contains_key(*key)) { return None; }
    Some(Plan { kind, values: bb.into_iter().map(|(k,v)| (k,Fp::from_data(v))).collect(), talent_atk: Fp::ZERO, attacks_sleep: false })
}

pub(crate) fn owns_first_talent(skill: &crate::skill::SkillDef) -> bool {
    skill.prefab.as_ref().and_then(|p| p.tv_attack.as_ref())
        .is_some_and(|p| p.kind == Kind::RandomEffects)
}
pub(crate) fn bind(skill: &mut crate::skill::SkillDef, _data: &crate::data::GameData, c: &Value, sc: &crate::snapshot::SquadChar) {
    let Some(prefab) = skill.prefab.as_mut().map(std::sync::Arc::make_mut) else { return; };
    let Some(p) = prefab.tv_attack.as_mut() else { return; };
    let Some(base) = prefab.active_buff_text.as_mut().map(std::sync::Arc::make_mut) else { return; };
    match p.kind {
        Kind::Drain | Kind::LifeLoss => base.attack.dtype = Some(crate::data::DamageType::Magical),
        Kind::LonePower | Kind::RandomPower => base.attack.dtype = Some(crate::data::DamageType::Physical),
        Kind::RandomEffects => {
            // The skill explicitly invokes its ordinary skill-active talent.
            let talent = crate::optalent::active_candidate(&c["talents"][0], sc.evolve_phase as i64, sc.level, sc.potential_rank).expect("skill-active damage talent");
            p.talent_atk = Fp::from_data(blackboard(&talent["blackboard"])["atk"]);
            skill.range_id = Some(talent["rangeId"].as_str().expect("skill-active talent range").into());
            base.attack.dtype = Some(crate::data::DamageType::Physical);
        }
        Kind::Sleep => {
            p.attacks_sleep = c["talents"].as_array().into_iter().flatten().filter_map(|t| crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank))
                .any(|t| t["description"].as_str().is_some_and(|s| s.contains("可以攻击") && s.contains("沉睡")));
        }
        _ => {}
    }
}

#[cfg(all(test, feature = "repo-tests"))] mod tests {
    #[test] fn missing_literal_operands_refuse() {
        assert!(super::compile(&serde_json::json!({"description":"攻击力+20%，每次攻击恢复相当于造成伤害20%的生命", "blackboard":[]})).is_none());
        assert!(super::compile(&serde_json::json!({"description":"生成一个未知装置", "blackboard":[]})).is_none());
        assert!(super::compile(&serde_json::json!({"description":"攻击力+20%，每次攻击恢复相当于造成伤害20%的生命，生成一个未知装置", "blackboard":[{"key":"atk","value":0.2},{"key":"heal_scale","value":0.2}]})).is_none());
    }
}
