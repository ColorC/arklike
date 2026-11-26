//! [STUB AuraAbility/TokenData/ElementDamageBarrier] Selected literal dependencies.
use crate::{
    fp::Fp,
    opskill::SkillPlan,
    skill::{blackboard, render},
    snapshot::SquadChar,
};
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ElementBarrier,
    Camera,
    Shield,
    Doll,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub token: String,
    pub life: Fp,
    pub stock: u32,
    pub element: Fp,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.values[k]
    }
}
pub fn compile(lv: &Value) -> Option<Result<SkillPlan, String>> {
    let bb = blackboard(&lv["blackboard"]);
    let (t, _, missing) = render(lv["description"].as_str()?, &bb);
    let (kind, keys): (Kind, &[&str]) = if t.starts_with("立即对攻击范围内所有友方单位进行一次治疗")
        && t.contains("范围损伤屏障")
    {
        (
            Kind::ElementBarrier,
            &["duration", "agoat2_s_2[shield].atk_scale"],
        )
    } else if t.starts_with("所有摄影车的攻击力")
        && t.contains("获得迷彩")
        && t.contains("持续时间无限")
    {
        (Kind::Camera, &["atk"])
    } else if t.contains("自身与机动盾牌防御力")
        && t.contains("机动盾牌持续时间")
        && t.contains("持续时间无限")
    {
        (Kind::Shield, &["atk", "def", "duration"])
    } else if t.starts_with("获得一个诅咒娃娃") && t.contains("15秒后自动销毁") {
        (Kind::Doll, &["atk", "def"])
    } else {
        return None;
    };
    Some((|| {
        if !missing.is_empty() || keys.iter().any(|k| !bb.contains_key(*k)) {
            return Err("literal dependency operands missing".into());
        }
        let p = Plan {
            kind,
            values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
            token: String::new(),
            life: if kind == Kind::Doll {
                Fp::from_int(15)
            } else {
                Fp::ZERO
            },
            stock: 0,
            element: Fp::ZERO,
        };
        Ok(SkillPlan {
            other_dependencies: Some(Arc::new(p)),
            summons: (kind != Kind::ElementBarrier).then(|| {
                Arc::new(crate::crowd_summons::Plan {
                    kind: crate::crowd_summons::Kind::EphemeralMelee,
                    deck_max_stack: if kind == Kind::Doll { 1 } else { 0 },
                    ..Default::default()
                })
            }),
            infinite: true,
            recover_sp_when_affecting: Some(false),
            ..Default::default()
        })
    })())
}
pub(crate) fn bind(
    s: &mut crate::skill::SkillDef,
    data: &crate::data::GameData,
    c: &Value,
    sc: &SquadChar,
) {
    let Some(p) = s
        .prefab
        .as_mut()
        .and_then(|p| Arc::make_mut(p).other_dependencies.as_mut())
        .map(Arc::make_mut)
    else {
        return;
    };
    if p.kind == Kind::ElementBarrier {
        p.element = crate::optalent::active_candidate(
            &c["trait"],
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        )
        .and_then(|t| blackboard(&t["blackboard"]).get("ep_heal_ratio").copied())
        .map(Fp::from_data)
        .expect("wandering medic recovery operand");
        return;
    }
    let talents: Vec<_> = c["talents"]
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
        .collect();
    let token = c["skills"][sc.skill_index]["overrideTokenKey"]
        .as_str()
        .or_else(|| talents.iter().find_map(|t| t["tokenKey"].as_str()))
        .or_else(|| {
            c["displayTokenDict"]
                .as_object()
                .filter(|m| m.len() == 1)
                .and_then(|m| m.keys().next().map(String::as_str))
        })
        .expect("selected token link");
    p.token = token.into();
    p.stock = if p.kind == Kind::Doll {
        0
    } else {
        talents
            .iter()
            .find_map(|t| {
                let board=blackboard(&t["blackboard"]);
                let text=crate::skill::render(t["description"].as_str().unwrap_or(""),&board).0;
                crate::talent_passive_tokens::carry_count(&text).or_else(||board.get("cnt").map(|n|*n as u32))
            })
            .expect("token starting inventory")
    };
    if p.kind == Kind::Shield {
        let raw = &data.character_table[token];
        p.life = raw["talents"]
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
            .find_map(|t| blackboard(&t["blackboard"]).get("duration").copied())
            .map(Fp::from_data)
            .expect("shield authored lifetime");
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn no_fragment_coverage() {
        assert!(super::compile(&serde_json::json!({"description":"所有摄影车的攻击力+10%，获得迷彩\\n持续时间无限","blackboard":[]})).unwrap().is_err());
    }
}
