//! [STUB OverwriteBattleData/extra_profession] Additional relic profession
//! eligibility preserves the operator's actual profession and deployment rules.
use crate::snapshot::SquadChar;
use serde_json::{json,Value};

pub fn project(part:&Value,phase:&Value,sc:&SquadChar,out:&mut Value)->Result<(),String>{
    if part["resKey"].is_string(){return Err("battle metadata resource not supported".into());}
    let Some(c)=crate::optalent::active_candidate(&part["overrideTraitDataBundle"],sc.evolve_phase as i64,sc.level,sc.potential_rank)else{return Ok(());};
    let b=c["blackboard"].as_array().ok_or("battle metadata blackboard absent")?;
    if b.len()!=2 || b.iter().any(|e|e["value"].as_f64()!=Some(0.)){return Err("battle metadata shape unsupported".into());}
    let text=|key:&str|b.iter().find(|e|e["key"]==key).and_then(|e|e["valueStr"].as_str());
    let tag=text("game_tag_meta").ok_or("battle metadata game tag absent")?;
    let profession=text("extra_profession").ok_or("battle metadata profession absent")?.to_ascii_uppercase();
    if crate::template::profession_bit(&profession)==0{return Err(format!("battle metadata profession {profession} unsupported"));}
    let actual=phase["$equipmentGameTag"].as_str().ok_or("battle metadata game context absent")?;
    if tag==actual {
        let mut values=out["$equipmentExtraProfessions"].as_array().cloned().unwrap_or_default();
        if !values.contains(&json!(profession)){values.push(json!(profession));}
        out["$equipmentExtraProfessions"]=json!(values);
    }
    Ok(())
}

impl crate::data::OperatorTemplate {
    pub fn relic_profession_mask(&self)->u32 {
        if matches!(self.profession.as_str(),"TOKEN"|"TRAP"){return crate::template::profession_bit(&self.profession);}
        std::iter::once(&self.profession).chain(self.relic_extra_professions.iter())
            .fold(0,|m,p|m|crate::template::profession_bit(p))
    }
}
