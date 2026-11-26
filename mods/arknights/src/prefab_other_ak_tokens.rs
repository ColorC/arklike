//! [STUB AttachOrDetachSkill/TokenOrHostTargetValidator/SpawnTokenOnTileByIDAbility]
//! Selected-level summon clauses. Token identities below are table links,
//! while behavior is selected from complete descriptions.
use crate::{attributes::{Attr, FormulaItem}, crowd_summons, data::GameData, fp::Fp, skill::{blackboard, render}, snapshot::SquadChar};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Tentacles, DeviceAttack, DeviceSp, DeviceTurret, BoundAttack, BoundTrue, Shadow }
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub mods: Vec<(Attr, FormulaItem, Fp)>,
    pub duration: Fp,
    pub token: String,
    pub initial: u32,
    pub cap: u32,
    pub respawn: Fp,
    pub token_values: BTreeMap<String, Fp>,
    pub token_skill: BTreeMap<String, Fp>,
    pub host_values: BTreeMap<String, Fp>,
    pub prepare_hits: u32,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp { self.values[k] }
    pub fn t(&self, k: &str) -> Fp { self.token_values[k] }
    pub fn ts(&self, k: &str) -> Fp { self.token_skill[k] }
    pub fn common_plan(&self) -> crowd_summons::Plan {
        // Ordinary stock/deploy/entity handling is shared with other devices;
        // this family supplies its explicit token actions through callbacks.
        crowd_summons::Plan { kind: crowd_summons::Kind::Equipment, scale: Fp::ZERO, radius: Fp::ZERO, ..Default::default() }
    }
    pub fn bound(&self) -> bool { matches!(self.kind, Kind::BoundAttack | Kind::BoundTrue) }
}
pub(crate) fn compile(lv: &Value, _source: &[Value]) -> Option<Result<Plan, String>> {
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    let (kind, keys): (_, &[&str]) = if text.contains("所有触手攻击力和防御力") {
        (Kind::Tentacles, &["atk", "def", "hp_recovery_per_sec"])
    } else if text.contains("装置使一名我方干员的攻击力") {
        (Kind::DeviceAttack, &["attack@atk_scale", "fake_scale"])
    } else if text.contains("装置使一名我方干员每3.5秒获得") {
        (Kind::DeviceSp, &["atk", "def", "fake_interval"])
    } else if text.contains("装置可被我方干员攻击但不会受伤") {
        (Kind::DeviceTurret, &["atk", "attack_speed"])
    } else if text.contains("Mon3tr的攻击力") && text.contains("攻击阻挡的所有敌人") {
        (Kind::BoundAttack, &["attack_speed", "attack@atk"])
    } else if text.contains("Mon3tr的防御力") && text.contains("逐渐降低至+0%") {
        (Kind::BoundTrue, &["attack@atk", "attack@def", "attack@hp_ratio"])
    } else if text.contains("周围的近战部署位召唤") && text.contains("立即流失") {
        (Kind::Shadow, &["atk", "hp_ratio"])
    } else { return None; };
    Some((|| {
        if !missing.is_empty() || keys.iter().any(|k| bb.get(*k).is_none_or(|v| !v.is_finite())) {
            return Err("token selected-level operand missing".into());
        }
        let mut mods = vec![];
        // '所有触手' applies only to tokens; the other unprefixed operands
        // here are the owner's own attack/defense/speed clauses.
        if kind != Kind::Tentacles {
            for (key, attr, formula) in [("atk", Attr::Atk, FormulaItem::Multiplier), ("def", Attr::Def, FormulaItem::Multiplier), ("attack_speed", Attr::AttackSpeed, FormulaItem::Addition)] {
                if let Some(&v) = bb.get(key) { mods.push((attr, formula, Fp::from_data(v))); }
            }
        }
        Ok(Plan { kind, values: bb.into_iter().map(|(k,v)| (k,Fp::from_data(v))).collect(), mods,
            duration: Fp::from_data(lv["duration"].as_f64().ok_or("token skill duration missing")?), token: String::new(), initial: 0, cap: 0, respawn: Fp::ZERO,
            token_values: BTreeMap::new(), token_skill: BTreeMap::new(), host_values: BTreeMap::new(), prepare_hits: 0 })
    })())
}

pub(crate) fn bind(p: &mut Plan, data: &GameData, c: &Value, sc: &SquadChar) -> Result<(), String> {
    let selected = &c["skills"][sc.skill_index];
    let talents: Vec<_> = c["talents"].as_array().into_iter().flatten().filter_map(|t| crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank)).collect();
    p.token = selected["overrideTokenKey"].as_str().or_else(|| talents.iter().find_map(|t|t["tokenKey"].as_str())).ok_or("token identity table link missing")?.into();
    let token = &data.character_table[&p.token];
    let phase = sc.evolve_phase.min(token["phases"].as_array().ok_or("token phases missing")?.len()-1);
    let frames = token["phases"][phase]["attributesKeyFrames"].as_array().ok_or("token stat frames missing")?;
    let base = &frames.last().ok_or("token stat frames empty")?["data"];
    p.respawn = Fp::from_data(base["respawnTime"].as_f64().ok_or("token respawn missing")?);
    p.cap = base["maxDeployCount"].as_u64().ok_or("token deploy cap missing")? as u32;
    for t in &talents {
        let b = blackboard(&t["blackboard"]);
        if t["tokenKey"].as_str() == Some(p.token.as_str()) || t["description"].as_str().is_some_and(|s|s.contains("支援装置")) {
            // [STUB RechargeToken] The deployment reset must use the same
            // prose carry count as the ordinary card initializer, not capacity.
            let text=crate::skill::render(t["description"].as_str().unwrap_or(""),&b).0;
            if let Some(v)=crate::talent_passive_tokens::carry_count(&text).or_else(||b.get("cnt").map(|v|*v as u32)) {p.initial=v;}
        }
        p.host_values.extend(b.into_iter().map(|(k,v)|(k,Fp::from_data(v))));
    }
    for t in token["talents"].as_array().into_iter().flatten().filter_map(|t|crate::optalent::active_candidate(t,phase as i64,sc.level,sc.potential_rank)) {
        let b=blackboard(&t["blackboard"]);
        // The hidden token talent's cap is a modifier on table maxDeployCount.
        if let Some(v)=b.get("max_deploy_count") { p.cap += *v as u32; }
        p.token_values.extend(b.into_iter().map(|(k,v)|(k,Fp::from_data(v))));
    }
    let token_skill = token["skills"][sc.skill_index]["skillId"].as_str().or_else(||token["skills"][0]["skillId"].as_str());
    if let Some(id)=token_skill {
        let levels=data.skill_table[id]["levels"].as_array().ok_or("token skill levels missing")?;
        let lv=&levels[sc.main_skill_lvl.saturating_sub(1).min(levels.len()-1)];
        p.token_skill=blackboard(&lv["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect();
        p.prepare_hits=lv["spData"]["spCost"].as_u64().ok_or("token skill SP cost missing")? as u32;
    }
    let required: &[&str]=match p.kind {
        Kind::DeviceAttack=>&["atk"], Kind::DeviceSp=>&["default.interval","hp_ratio"], Kind::DeviceTurret=>&["damage_resistance"], Kind::Shadow=>&["damage_scale"], _=>&[],
    };
    if required.iter().any(|k|!p.token_values.contains_key(*k)) {return Err("token passive operand missing".into());}
    let skill_required:&[&str]=match p.kind {Kind::DeviceAttack=>&["talent_scale"],Kind::DeviceSp=>&["s2.interval","s2.hp_ratio"],Kind::DeviceTurret=>&["atk_scale","atk_scale_2","hp_ratio"],_=>&[]};
    if skill_required.iter().any(|k|!p.token_skill.contains_key(*k)) {return Err("token active operand missing".into());}
    if p.kind==Kind::DeviceTurret&&p.prepare_hits==0{return Err("turret skill requires a positive hit charge cost".into());}
    if p.bound() && p.initial!=1 {return Err("bound summon stock must contain its one linked token".into());}
    Ok(())
}

#[cfg(all(test, feature = "repo-tests"))]mod tests {
    #[test] fn unrecognized_token_text_is_not_accepted() { assert!(super::compile(&serde_json::json!({"description":"未知召唤机制","blackboard":[]}),&[]).is_none()); }
}

pub(crate) fn owns_talent(p:&Plan,index:usize)->bool{match p.kind{Kind::DeviceAttack|Kind::DeviceSp|Kind::DeviceTurret|Kind::BoundAttack|Kind::BoundTrue=>index<2,_=>index==0}}
