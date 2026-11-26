//! [STUB ActiveBuffAbility] Puppet buffs and wolf cooperation use authored
//! skill/talent boards. Names below describe prose shapes, never skill IDs.
use crate::{
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    PuppetGuard,
    PuppetRanged,
    WolfCooperation,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub duration: Fp,
    pub max_tokens: usize,
    pub wolf_interval: Fp,
    pub penetration: Fp,
}
impl Plan {
    pub fn v(&self, k: &str) -> Fp {
        self.values[k]
    }
}
pub fn compile(lv: &Value) -> Option<Plan> {
    let b = blackboard(&lv["blackboard"]);
    let (t, _, missing) = render(lv["description"].as_str()?, &b);
    if !missing.is_empty() || b.values().any(|v| !v.is_finite()) {
        return None;
    }
    let (kind, keys): (Kind, &[&str]) = if t.contains("木偶舞者的阻挡数") {
        (Kind::PuppetGuard, &["atk", "block_cnt", "max_hp", "def"])
    } else if t.contains("木偶舞者变为远程攻击") && t.contains("重新生成") {
        (
            Kind::PuppetRanged,
            &["attack_speed", "tecno_s_2[token][mode].attack_speed"],
        )
    } else if t.contains("狼群与伺夜") && t.contains("攻击变为三连击") {
        (
            Kind::WolfCooperation,
            &["value", "interval", "cost", "attack@vigil_s_3.atk_scale"],
        )
    } else {
        return None;
    };
    if keys.iter().any(|k| !b.contains_key(*k)) {
        return None;
    }
    Some(Plan {
        kind,
        values: b.into_iter().map(|(k, v)| (k, Fp::from_data(v))).collect(),
        duration: Fp::from_data(lv["duration"].as_f64()?),
        max_tokens: 0,
        wolf_interval: Fp::ZERO,
        penetration: Fp::ZERO,
    })
}
pub(crate) fn owns_talent(s: &crate::skill::SkillDef, index: usize) -> bool {
    s.prefab
        .as_ref()
        .and_then(|p| p.tv_tokens.as_ref())
        .is_some_and(|p| index == 0 || p.kind == Kind::WolfCooperation && index == 1)
}
pub(crate) fn bind(
    s: &mut crate::skill::SkillDef,
    data: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
)->Result<(),String> {
    let Some(p)=s.prefab.as_mut().map(std::sync::Arc::make_mut).and_then(|p|p.tv_tokens.as_mut())else{return Ok(());};
    let first=crate::optalent::active_candidate(&c["talents"][0],sc.evolve_phase as i64,sc.level,sc.potential_rank).ok_or("summon first talent missing")?;
    let board=blackboard(&first["blackboard"]);
    if p.kind!=Kind::WolfCooperation{
        let n=*board.get("max_token_cnt").filter(|n|n.is_finite()&&**n>=1.&&n.fract()==0.).ok_or("literal puppet capacity missing or invalid")?;
        p.max_tokens=n as usize;
    }else{
        p.max_tokens=1;
        let token=&data.character_table[first["tokenKey"].as_str().ok_or("wolf token link missing")?];
        let talent=crate::optalent::active_candidate(&token["talents"][0],sc.evolve_phase as i64,sc.level,sc.potential_rank).ok_or("wolf shadow interval talent missing")?;
        let b=blackboard(&talent["blackboard"]);
        p.wolf_interval=Fp::from_data(*b.get("interval").filter(|n|n.is_finite()&&**n>0.).ok_or("wolf shadow interval missing or invalid")?);
        if let Some(t)=crate::optalent::active_candidate(&c["talents"][1],sc.evolve_phase as i64,sc.level,sc.potential_rank){
            let b=blackboard(&t["blackboard"]);p.penetration=Fp::from_data(*b.get("def_penetrate_fixed").filter(|n|n.is_finite()).ok_or("wolf penetration missing or invalid")?);
        }
    }Ok(())
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn missing_selected_puppet_capacity_is_an_error_instead_of_a_panic(){
        let d=crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let sc:crate::snapshot::SquadChar=serde_json::from_value(serde_json::json!({"charId":"char_4164_tecno","evolvePhase":2,"level":50,"mainSkillLvl":1})).unwrap();
        let mut c=d.character_table["char_4164_tecno"].clone();
        let mut skill=crate::skill::compile_for(&d.skill_table,"skchr_tecno_1",1,Some(&sc.char_id)).unwrap();
        assert!(super::bind(&mut skill,&d,&c,&sc).is_ok());
        for t in c["talents"][0]["candidates"].as_array_mut().unwrap(){t["blackboard"]=serde_json::json!([]);}
        assert_eq!(super::bind(&mut skill,&d,&c,&sc),Err("literal puppet capacity missing or invalid".into()));
    }
    #[test]
    fn compound_requires_all_operands() {
        assert!(super::compile(&serde_json::json!({"description":"木偶舞者的阻挡数+1，生命上限+50%，防御力+100%","duration":25,"blackboard":[]})).is_none());
        assert!(super::compile(
            &serde_json::json!({"description":"生成未知装置","duration":25,"blackboard":[]})
        )
        .is_none());
    }
}
