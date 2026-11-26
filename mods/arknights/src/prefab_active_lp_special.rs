//! [STUB ActiveBuffAbility] Literal compound support, summon and trait clauses.
//! Description shapes choose behaviours; selected character data supplies links.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cleanse,
    GroupStart,
    OutsideDodge,
    TokenGuard,
    RetainTrait,
    LiberatorBasic,
    RepelAura,
    TalentGuard,
    Lure,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub talents: Vec<BTreeMap<String, Fp>>,
    pub group: BTreeSet<String>,
    pub token_range: Vec<(i32, i32)>,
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
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let bb = blackboard(&lv["blackboard"]);
    let (t, _, m) = render(lv["description"].as_str()?, &bb);
    if !m.is_empty() {
        return None;
    }
    let (kind, keys): (Kind, &[&str]) =
        if t.contains("自身免疫异常状态") && t.contains("清除异常状态") {
            (
                Kind::Cleanse,
                &["max_hp", "lessng_s3[atk_scale].atk_scale", "magical_value"],
            )
        } else if t.contains("技能就绪的") && t.contains("同时开启技能") {
            (Kind::GroupStart, &["atk", "attack@max_target"])
        } else if t.contains("来自范围外的物理或法术伤害") {
            (
                Kind::OutsideDodge,
                &["atk", "def", "prob", "attack@force", "taunt_level"],
            )
        } else if t.contains("技能结束后樱桃三号销毁自身") {
            (
                Kind::TokenGuard,
                &[
                    "atk",
                    "mitm_s_2[to_token].block_cnt",
                    "mitm_s_2[to_token].def",
                    "mitm_s_2[cost].cost",
                    "mitm_s_2[cost].interval",
                    "mitm_s_2[cost].display",
                ],
            )
        } else if t.contains("特性效果不重置") && t.contains("击倒敌人") {
            (Kind::RetainTrait, &["attack@atk_scale", "base_attack_time"])
        } else if t.starts_with("攻击造成相当于")
            && t.contains("攻击力的物理伤害")
            && t.contains("防御力+")
        {
            (Kind::LiberatorBasic, &["attack@atk_scale", "def"])
        } else if t.contains("向外扩散的波纹") && t.contains("第二天赋") {
            (Kind::RepelAura, &["atk", "talent_scale", "attack@force"])
        } else if t.contains("天赋效果提升至") && t.starts_with("防御力+") {
            (Kind::TalentGuard, &["def", "talent_scale"])
        } else if t.contains("本能的召唤") && t.contains("诱导") {
            (
                Kind::Lure,
                &[
                    "attack_speed",
                    "talent@range_radius",
                    "max_target",
                    "buff_time",
                    "interval_damage",
                    "atk_scale",
                    "ep_damage_ratio_token",
                    "cnt",
                ],
            )
        } else {
            return None;
        };
    if keys.iter().any(|k| !bb.contains_key(*k)) || bb.values().any(|v| !v.is_finite()) {
        return None;
    }
    let mut values: BTreeMap<_, _> = bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect();
    values.insert(
        "skill_duration".into(),
        Fp::from_data(lv["duration"].as_f64()?),
    );
    Some(Plan {
        kind,
        values,
        talents: vec![],
        group: BTreeSet::new(),
        token_range: vec![],
    })
}
pub(crate) fn bind(
    skill: &mut crate::skill::SkillDef,
    data: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
) {
    let Some(p) = skill
        .prefab
        .as_mut()
        .and_then(|p| std::sync::Arc::make_mut(p).active_buff_text.as_mut())
    else {
        return;
    };
    let base = std::sync::Arc::make_mut(p);
    if base
        .lp_special
        .as_ref()
        .is_some_and(|p| p.kind == Kind::Cleanse)
        && !base
            .mods
            .iter()
            .any(|(a, _, _)| *a == crate::attributes::Attr::MaxHp)
    {
        let value = base.lp_special.as_ref().unwrap().v("max_hp");
        base.mods.push((
            crate::attributes::Attr::MaxHp,
            crate::attributes::FormulaItem::Multiplier,
            value,
        ));
    }
    let Some(p) = base.lp_special.as_mut() else {
        return;
    };
    p.talents = c["talents"]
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
            .map(|t| {
                blackboard(&t["blackboard"])
                    .into_iter()
                    .map(|(k, v)| (k, Fp::from_data(v)))
                    .collect()
            })
            .unwrap_or_default()
        })
        .collect();
    if p.kind == Kind::GroupStart {
        let group = c["teamId"].as_str().expect("group activation team");
        p.group = data
            .character_table
            .as_object()
            .unwrap()
            .iter()
            .filter(|(_, c)| c["teamId"].as_str() == Some(group))
            .map(|(id, _)| id.clone())
            .collect();
    }
    if matches!(p.kind, Kind::RetainTrait | Kind::LiberatorBasic)
        && c["subProfessionId"] == "librator"
    {
        let t = crate::optalent::active_candidate(
            &c["trait"],
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        )
        .expect("liberator trait");
        let bb = blackboard(&t["blackboard"]);
        p.values
            .insert("trait_max_atk".into(), Fp::from_data(bb["atk"]));
        p.values
            .insert("trait_ramp".into(), Fp::from_data(bb["max_stack_cnt"]));
    }
    if matches!(p.kind, Kind::Lure | Kind::TokenGuard) {
        let selected = &c["skills"][sc.skill_index];
        let token = selected["overrideTokenKey"]
            .as_str()
            .or_else(|| {
                c["talents"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|t| {
                        crate::optalent::active_candidate(
                            t,
                            sc.evolve_phase as i64,
                            sc.level,
                            sc.potential_rank,
                        )
                    })
                    .find_map(|t| t["tokenKey"].as_str())
            })
            .expect("skill token");
        let raw = &data.character_table[token];
        let phase = sc
            .evolve_phase
            .min(raw["phases"].as_array().unwrap().len() - 1);
        let ph = &raw["phases"][phase];
        p.token_range = data
            .range_grids(ph["rangeId"].as_str().expect("token range"))
            .expect("token range grids");
        p.values.insert(
            "token_redeploy".into(),
            Fp::from_data(
                ph["attributesKeyFrames"][0]["data"]["respawnTime"]
                    .as_f64()
                    .expect("token redeployment"),
            ),
        );
        if p.kind == Kind::TokenGuard {
            let t = crate::optalent::active_candidate(
                &c["talents"][0],
                sc.evolve_phase as i64,
                sc.level,
                sc.potential_rank,
            )
            .expect("token refresh talent");
            let text = t["description"].as_str().expect("refresh description");
            let seconds = text
                .split("秒后自动刷新")
                .next()
                .and_then(|s| s.rsplit(|c: char| !c.is_ascii_digit()).next())
                .and_then(|s| s.parse::<i64>().ok())
                .expect("literal refresh seconds");
            p.values
                .insert("token_refresh".into(), Fp::from_int(seconds));
        }
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn complete_literal_operands_required() {
        assert!(super::compile(&serde_json::json!({"description":"自身免疫异常状态，并清除异常状态","duration":20,"blackboard":[]})).is_none());
    }
}
