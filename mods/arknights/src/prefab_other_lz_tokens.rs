//! [STUB GlobalAuraAbility/SpawnTokenOnTileByIDAbility/PassiveBuffAbility]
//! Selected prose, blackboards and authored token links for the O09 token family.
use crate::{
    attributes::{Attr, FormulaItem},
    crowd_summons,
    data::GameData,
    fp::Fp,
    opskill::SkillPlan,
    skill::{blackboard, render},
    snapshot::SquadChar,
};
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ClockSpeed,
    LaserDrone,
    BombDrone,
    DeviceGuard,
    DeviceCharge,
    DevicePlatform,
    Sword,
    Lion,
    Styler,
    SleepMinions,
    Sea,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub token_values: BTreeMap<String, Fp>,
    pub token: String,
    pub stock: u32,
    pub cap: u32,
    pub token_sp: Fp,
    pub token_life: Option<Fp>,
    pub token_range: Vec<(i32, i32)>,
    pub mods: Vec<(Attr, FormulaItem, Fp)>,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.values[k]
    }
    pub fn t(&self, k: &str) -> Fp {
        self.token_values[k]
    }
}
fn shape(lv: &Value) -> Option<(Kind, &'static [&'static str])> {
    let bb = blackboard(&lv["blackboard"]);
    let (t, _, _) = render(lv["description"].as_str()?, &bb);
    Some(if t.contains("衡沙和所有发条羽兽攻击速度") {
        (Kind::ClockSpeed, &["attack_speed"])
    } else if t.contains("无人机可以部署在近战位") && t.contains("无人机变为群体攻击")
    {
        (Kind::LaserDrone, &["attack_speed"])
    } else if t.contains("无人机可以部署在远程位") && t.contains("爆炸范围扩大") {
        (Kind::BombDrone, &["atk"])
    } else if t.contains("装置使前方干员防御力提升") {
        (Kind::DeviceGuard, &["atk", "def", "talent@def"])
    } else if t.contains("立即激活场上装置") {
        (
            Kind::DeviceCharge,
            &[
                "attack@nasti_s2[update_shield].interval",
                "attack@nasti_s2[update_shield].shield_each_hp_rate",
                "talent@shield_max_hp_rate",
                "talent@shield_each_hp_rate",
            ],
        )
    } else if t.contains("装置可建造并升级一个") {
        (Kind::DevicePlatform, &["atk", "def"])
    } else if t.contains("召唤一把\"耀阳\"") {
        (Kind::Sword, &["atk", "def", "value", "value2"])
    } else if t.contains("召唤“黄金盟誓”") {
        (
            Kind::Lion,
            &["atk", "base_attack_time", "attack@max_target"],
        )
    } else if t.contains("技能结束时获得一个造型仪") {
        (
            Kind::Styler,
            &["def", "block_cnt", "robrta_s_2[recharge].cnt"],
        )
    } else if t.contains("技能期间目标被击倒时额外召唤") && t.contains("悲叹的仆役")
    {
        (
            Kind::SleepMinions,
            &[
                "atk_scale",
                "additional_token_cnt",
                "hit_duration",
                "interval",
                "max_target",
            ],
        )
    } else {
        return None;
    })
}
fn summon() -> crowd_summons::Plan {
    crowd_summons::Plan {
        kind: crowd_summons::Kind::EphemeralMelee,
        deck_max_stack: 0,
        ..Default::default()
    }
}
pub fn compile(lv: &Value) -> Option<Result<SkillPlan, String>> {
    let (kind, keys) = shape(lv)?;
    Some((|| {
        let bb = blackboard(&lv["blackboard"]);
        let (_, _, missing) = render(
            lv["description"]
                .as_str()
                .ok_or("token description missing")?,
            &bb,
        );
        if !missing.is_empty()
            || keys
                .iter()
                .any(|k| bb.get(*k).is_none_or(|v| !v.is_finite()))
        {
            return Err("O09 token selected blackboard missing".into());
        }
        if keys
            .iter()
            .filter(|k| k.contains("interval"))
            .any(|k| bb[*k] <= 0.)
        {
            return Err("O09 token interval invalid".into());
        }
        let mut mods = vec![];
        for (k, a, f) in [
            ("atk", Attr::Atk, FormulaItem::Multiplier),
            ("def", Attr::Def, FormulaItem::Multiplier),
            (
                "base_attack_time",
                Attr::BaseAttackTime,
                FormulaItem::Addition,
            ),
            ("block_cnt", Attr::BlockCnt, FormulaItem::Addition),
        ] {
            if let Some(v) = bb.get(k) {
                mods.push((a, f, Fp::from_data(*v)));
            }
        }
        let p = Plan {
            kind,
            values: bb.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
            token_values: Default::default(),
            token: String::new(),
            stock: 0,
            cap: 0,
            token_sp: Fp::ZERO,
            token_life: None,
            token_range: vec![],
            mods,
        };
        Ok(SkillPlan {
            other_lz_tokens: Some(Arc::new(p)),
            summons: Some(Arc::new(summon())),
            recover_sp_when_affecting: Some(false),
            ..Default::default()
        })
    })())
}
/// A sea creature extends the existing bard plan; it never replaces it.
pub fn augment(p: &mut SkillPlan, lv: &Value) {
    let text = lv["description"].as_str().unwrap_or("");
    if !text.contains("浊心斯卡蒂") && !text.contains("自身与海嗣") {
        return;
    }
    if p.other_lz.is_none() {
        return;
    }
    p.summons = Some(Arc::new(summon()));
    p.other_lz_tokens = Some(Arc::new(Plan {
        kind: Kind::Sea,
        values: blackboard(&lv["blackboard"])
            .into_iter()
            .map(|(k, v)| (k, Fp::from_data(v)))
            .collect(),
        token_values: Default::default(),
        token: String::new(),
        stock: 1,
        cap: 1,
        token_sp: Fp::ZERO,
        token_life: None,
        token_range: vec![],
        mods: vec![],
    }));
}
fn candidate<'a>(c: &'a Value, sc: &SquadChar) -> Option<&'a Value> {
    crate::optalent::active_candidate(c, sc.evolve_phase as i64, sc.level, sc.potential_rank)
}
fn read_number_after(text: &str, marker: &str) -> Option<u32> {
    let tail = text.split_once(marker)?.1;
    let n: String = tail
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    n.parse().ok()
}
pub(crate) fn bind(skill: &mut crate::skill::SkillDef, d: &GameData, c: &Value, sc: &SquadChar) {
    let Some(p) = skill
        .prefab
        .as_mut()
        .and_then(|p| Arc::make_mut(p).other_lz_tokens.as_mut())
        .map(Arc::make_mut)
    else {
        return;
    };
    let talents: Vec<_> = c["talents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| candidate(t, sc))
        .collect();
    let token = c["skills"][sc.skill_index]["overrideTokenKey"]
        .as_str()
        .or_else(|| talents.iter().find_map(|t| t["tokenKey"].as_str()))
        .or_else(|| {
            c["displayTokenDict"]
                .as_object()
                .filter(|m| m.len() == 1)
                .and_then(|m| m.keys().next().map(String::as_str))
        });
    let Some(token) = token else {
        skill.family = crate::skill::Family::Unsupported("token_link_missing");
        return;
    };
    p.token = token.into();
    let raw = &d.character_table[token];
    for t in &talents {
        let bb = blackboard(&t["blackboard"]);
        for (k, v) in &bb {
            p.token_values
                .insert(format!("owner@{k}"), Fp::from_data(*v));
        }
        // [STUB RechargeToken] Reset-to-stock callbacks share the prose carry count.
        let text=render(t["description"].as_str().unwrap_or(""),&bb).0;
        if let Some(n)=crate::talent_passive_tokens::carry_count(&text).or_else(||bb.get("cnt").map(|n|*n as u32)) {
            p.stock=n;
        }
        if let Some(n) = bb.get("max_token_cnt") {
            p.cap = *n as u32;
        }
        let (t, _, _) = render(t["description"].as_str().unwrap_or(""), &bb);
        for marker in ["最多同时部署", "最多可部署", "最多部署"] {
            if let Some(cap) = read_number_after(&t, marker) {
                p.cap = cap;
            }
        }
    }
    let phase = sc.evolve_phase.min(
        raw["phases"]
            .as_array()
            .map_or(1, Vec::len)
            .saturating_sub(1),
    );
    if p.cap == 0 {
        p.cap = raw["phases"][phase]["attributesKeyFrames"][0]["data"]["maxDeployCount"]
            .as_u64()
            .unwrap_or(0) as u32;
    }
    let ts = raw["skills"][sc.skill_index]["skillId"]
        .as_str()
        .or_else(|| raw["skills"][phase]["skillId"].as_str())
        .or_else(|| raw["skills"][0]["skillId"].as_str());
    if let Some(id) = ts {
        if let Some(levels) = d.skill_table[id]["levels"].as_array() {
            let lv = &levels[sc
                .main_skill_lvl
                .saturating_sub(1)
                .min(levels.len().saturating_sub(1))];
            for (k, v) in blackboard(&lv["blackboard"]) {
                p.token_values.insert(k, Fp::from_data(v));
            }
            if let Some(v) = lv["spData"]["spCost"].as_f64() {
                p.token_sp = Fp::from_data(v);
            }
        }
    }
    for t in raw["talents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| candidate(t, sc))
    {
        for (k, v) in blackboard(&t["blackboard"]) {
            p.token_values
                .insert(format!("trait@{k}"), Fp::from_data(v));
        }
        if let Some(r) = t["rangeId"].as_str() {
            if let Some(g) = d.range_grids(r) {
                p.token_range = g;
            }
        }
    }
    if p.token_range.is_empty() {
        if let Some(r) = raw["phases"][phase]["rangeId"].as_str() {
            if let Some(g) = d.range_grids(r) {
                p.token_range = g;
            }
        }
    }
    if let Some(v) = raw["phases"][phase]["attributesKeyFrames"][0]["data"]["respawnTime"].as_f64()
    {
        p.token_values
            .insert("respawn_time".into(), Fp::from_data(v));
    }
    p.token_life = p.token_values.get("trait@duration").copied();
    if p.kind == Kind::DeviceCharge {
        p.cap = 2;
    }
    if p.kind == Kind::DeviceGuard || p.kind == Kind::DevicePlatform {
        p.cap = 2;
    }
    if p.kind == Kind::SleepMinions {
        p.stock = 0;
    }
    if p.kind == Kind::Sea {
        p.stock = 1;
        p.cap = 1;
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn prose_shape_requires_all_selected_operands() {
        let l = serde_json::json!({"description":"衡沙和所有发条羽兽攻击速度+{attack_speed}","blackboard":[]});
        assert!(compile(&l).unwrap().is_err());
        assert!(compile(&serde_json::json!({"description":"未实现效果"})).is_none());
    }
}
