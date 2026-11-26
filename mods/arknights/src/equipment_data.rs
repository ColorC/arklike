//! Equipment talent data is a producer for the ordinary talent compiler.
//! Resource parts compile through the ordinary component and talent hosts.
use crate::snapshot::SquadChar;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub(crate) struct Tables {
    uniequip: Value,
    battle: Value,
    favor: Value,
}

#[cfg(all(test, feature = "repo-tests"))]
mod evidence_initial_tests {
    use super::*;
    use crate::fp::Fp;
    fn setup()->(Tables,Value,SquadChar) {
        let tables=Tables {uniequip:json!({"equipDict":{"badge":{"type":"INITIAL","charId":"text_char"},
            "actual":{"type":"ADVANCED","charId":"text_char","unlockEvolvePhase":0,"unlockLevel":1}}}),
            battle:json!({"actual":{"phases":[{"equipLevel":1,"attributeBlackboard":[{"key":"attack_speed","value":7.}]}]}}),favor:json!({})};
        let sc=serde_json::from_value(json!({"charId":"text_char","evolvePhase":0,"level":1,"currentEquip":"badge"})).unwrap();
        (tables,json!({"potentialRanks":[],"phases":[{"attributesKeyFrames":[{"level":1,"data":{"attackSpeed":100.0}}]}]}),sc)
    }
    // TEXT INITIAL证章没有战斗属性。This is an evidence-only recognition,
    // not an unknown-module level=1 fallback or a change to the battle reader.
    #[test]
    fn initial_badge_has_proven_empty_attribute_operands() {
        let (tables,c,sc)=setup();
        assert_eq!(tables.evidence_progression(&c,&sc).unwrap().attributes(&c,0,1).unwrap().fp("attackSpeed"),Fp::from_int(100));
        assert!(tables.progression(&c,&sc).is_err());
    }
    // TEXT Actual module attack speed+7 requires its selected level.
    #[test]
    fn actual_modules_still_require_exact_level() {
        let (tables,c,mut sc)=setup();sc.current_equip=Some("actual".into());
        assert!(tables.evidence_progression(&c,&sc).is_err());
        sc.current_equip=Some("{\"key\":\"actual\",\"level\":1}".into());
        assert_eq!(tables.evidence_progression(&c,&sc).unwrap().attributes(&c,0,1).unwrap().fp("attackSpeed"),Fp::from_int(107));
    }
    // TEXT Wrong owner or newly supplied battle data is not a known-empty badge.
    #[test]
    fn initial_badge_inconsistency_is_not_silently_discarded() {
        let (mut tables,c,sc)=setup();
        tables.uniequip["equipDict"]["badge"]["charId"]=json!("other");
        assert!(tables.evidence_progression(&c,&sc).is_err());
        tables.uniequip["equipDict"]["badge"]["charId"]=json!("text_char");
        tables.battle["badge"]=json!({"phases":[]});
        assert!(tables.evidence_progression(&c,&sc).is_err());
    }
}

impl Tables {
    pub(crate) fn load(data: &crate::data::GameData) -> Result<Self, String> {
        let read = |name:&str| data.read_table(&format!("excel/{name}"));
        Ok(Self { uniequip: read("uniequip_table.json")?, battle: read("battle_equip_table.json")?, favor: read("favor_table.json")? })
    }

    /// The selected key names its owner's INITIAL badge (no module).
    pub(crate) fn is_initial(&self,key:&str,char_id:&str)->Result<bool,String>{
        let Some(meta)=self.uniequip["equipDict"].get(key).filter(|m|m["type"]=="INITIAL") else {return Ok(false);};
        if meta["charId"].as_str()!=Some(char_id){return Err("initial equipment owner mismatch".into());}
        if self.battle.get(key).is_some(){return Err("initial equipment unexpectedly has battle operands".into());}
        Ok(true)
    }
    pub(crate) fn character(&self, c: &Value, sc: &SquadChar, game_tag:Option<&str>,map_data:Option<&Value>) -> Result<Value, String> {
        let mut out=apply_data_only(&self.uniequip,&context_battle(&self.uniequip,&self.battle,sc,game_tag,map_data)?,c,sc)?;
        out["$equipmentGameTag"]=json!(game_tag);if let Some(map)=map_data {out["$equipmentMapData"]=json!({"tags":map.get("tags")});}Ok(out)
    }

    /// favor_table battlePhase of `favor_point` (the card's favorBattlePhase).
    pub(crate) fn favor_battle_phase(&self,favor_point:i64)->Result<i64,String>{
        crate::progression::favor_battle_phase(&self.favor,favor_point)
    }
    pub(crate) fn progression(&self,c:&Value,sc:&SquadChar)->Result<crate::progression::Plan,String>{
        let attrs=if sc.current_equip.is_some(){let (meta,phase)=selected(&self.uniequip,&self.battle,sc)?;
            unlocked(meta,sc).then_some(&phase["attributeBlackboard"])}else{None};
        crate::progression::compile(c,sc,&self.favor,attrs)
    }
    /// Evidence reconstruction only: INITIAL is a data-declared badge with
    /// no battle entry, so it has no attribute operands or upgrade level.
    /// Unknown / real modules still take the strict ordinary selection path.
    pub(crate) fn evidence_progression(&self,c:&Value,sc:&SquadChar)->Result<crate::progression::Plan,String>{
        if let Some(raw)=sc.current_equip.as_deref() {
            let parsed:Option<Value>=serde_json::from_str(raw).or_else(|_|serde_json::from_str(&raw.replace('\'',"\""))).ok();
            let key=parsed.as_ref().and_then(|v|v["key"].as_str()).unwrap_or(raw);
            if let Some(meta)=self.uniequip["equipDict"].get(key).filter(|m|m["type"]=="INITIAL") {
                if meta["charId"].as_str()!=Some(sc.char_id.as_str()){return Err("initial equipment owner mismatch".into());}
                if self.battle.get(key).is_some(){return Err("initial equipment unexpectedly has battle operands".into());}
                let mut bare=sc.clone();bare.current_equip=None;
                return self.progression(c,&bare);
            }
        }
        self.progression(c,sc)
    }
    pub(crate) fn parts(&self,c:&Value,sc:&SquadChar,game_tag:Option<&str>,characters:&Value,map_data:Option<&Value>)->Result<RuntimePlan,String>{
        let battle=context_battle(&self.uniequip,&self.battle,sc,game_tag,map_data)?;
        let mut plan=runtime_parts(&self.uniequip,&battle,c,sc)?;
        let (meta,phase)=selected(&self.uniequip,&battle,sc)?;
        if !unlocked(meta,sc){return Ok(plan);}
        let mut ids=BTreeSet::new();
        // A module can modify a token supplied by another selected skill.
        // Compile every authored token link; runtime still creates only the
        // token actually linked by the selected skill.
        for skill in c["skills"].as_array().into_iter().flatten(){
            if let Some(id)=skill["overrideTokenKey"].as_str(){ids.insert(id.to_string());}
        }
        for talent in c["talents"].as_array().into_iter().flatten(){
            if let Some(id)=crate::optalent::active_candidate(talent,sc.evolve_phase as i64,sc.level,sc.potential_rank).and_then(|t|t["tokenKey"].as_str()){ids.insert(id.to_string());}
        }
        ids.extend(phase["tokenAttributeBlackboard"].as_object().into_iter().flat_map(|m|m.keys().cloned()));
        if ids.is_empty()&&phase["parts"].as_array().into_iter().flatten().any(|p|p["isToken"]==true){
            ids.extend(c["displayTokenDict"].as_object().into_iter().flat_map(|m|m.keys().cloned()));
            if ids.is_empty(){return Err("module token owner has no selected token link".into());}
        }
        for id in ids {
            crate::equipment_token_hosts::occupied_character_count(&id)?;
            let raw=characters.get(&id).ok_or_else(||format!("module token {id} missing"))?;
            let data=self.token(raw,&id,sc,game_tag,map_data)?;
            let runtime=runtime_parts_for(&self.uniequip,&battle,&data,sc,true)?;
            plan.tokens.insert(id,TokenPlan{parts:runtime.parts,abilities:runtime.abilities,effects:runtime.effects,token_hosts:runtime.token_hosts,mode_plans:runtime.mode_plans});
        }
        Ok(plan)
    }

    pub(crate) fn token(&self,c:&Value,id:&str,sc:&SquadChar,game_tag:Option<&str>,map_data:Option<&Value>)->Result<Value,String>{
        let battle=context_battle(&self.uniequip,&self.battle,sc,game_tag,map_data)?;
        let (meta,phase)=selected(&self.uniequip,&battle,sc)?;
        if !unlocked(meta,sc){return Ok(c.clone());}
        let data=apply_character(&self.uniequip,&battle,c,sc,true)?;
        token_attributes(&data, &phase["tokenAttributeBlackboard"][id])
    }
}

/// [STUB EquipmentData.tokenAttributeBlackboard] Per-token table additions
/// apply before level interpolation, including card cost and deployment caps.
/// They are flat additions; percentage talent modifiers stay in the talent host.
pub fn token_attributes(c:&Value,board:&Value)->Result<Value,String>{
    if board.is_null(){return Ok(c.clone());}
    let entries=board.as_array().ok_or("module token attributes must be an array")?;
    let mut out=c.clone();
    for e in entries {
        let key=e["key"].as_str().ok_or("module token attribute key missing")?;
        let value=e["value"].as_f64().filter(|n|n.is_finite()).ok_or("module token attribute value invalid")?;
        let field=match key {
            "max_hp"=>"maxHp","atk"=>"atk","def"=>"def","magic_resistance"=>"magicResistance",
            "attack_speed"=>"attackSpeed","base_attack_time"=>"baseAttackTime","cost"=>"cost",
            "respawn_time"=>"respawnTime","block_cnt"=>"blockCnt",
            "max_deploy_count"=>"maxDeployCount","max_deck_stack_cnt"=>"maxDeckStackCnt",
            _=>return Err(format!("module token attribute {key} unsupported")),
        };
        for p in out["phases"].as_array_mut().ok_or("token phases missing")? {
            for f in p["attributesKeyFrames"].as_array_mut().ok_or("token attribute frames missing")? {
                let old=f["data"][field].as_f64().ok_or_else(||format!("token {field} missing"))?;
                f["data"][field]=if matches!(field,"maxDeckStackCnt"|"maxDeployCount") {
                    if (old+value).fract()!=0.0||old+value<0.0{return Err(format!("token {field} must remain a nonnegative integer"));}
                    json!((old+value) as u64)
                }else{json!(old+value)};
            }
        }
    }
    Ok(out)
}

// [STUB EquipmentData.validInGameTag] The battle supplies its actual mode.
// An explicit different mode disables the part; an absent context refuses it.
fn context_battle(uniequip:&Value,battle:&Value,sc:&SquadChar,game_tag:Option<&str>,map_data:Option<&Value>)->Result<Value,String>{
    let (meta,phase)=selected(uniequip,battle,sc)?;
    let raw=sc.current_equip.as_deref().ok_or("module selection absent")?;
    let eq:Value=serde_json::from_str(raw).or_else(|_|serde_json::from_str(&raw.replace('\'',"\""))).map_err(|_|"module snapshot invalid")?;
    let mut phase=phase.clone();
    phase["$equipmentGameTag"]=json!(game_tag);
    phase["$equipmentMapData"]=json!(map_data.map(|map|json!({"tags":map.get("tags")})));
    let mut parts=Vec::new();
    for part in phase["parts"].as_array().ok_or("module parts missing")?{
        if !unlocked(meta,sc){continue;}
        let mut part=part.clone();
        if let Some(required)=part["validInGameTag"].as_str(){
            let actual=game_tag.ok_or("module validInGameTag context not supplied")?;
            if required!=actual{continue;}
            part["validInGameTag"]=Value::Null;
        }
        // [STUB EquipmentData.validInMapTag] The ordinary level MapData
        // supplies exact tags. Missing context refuses; a known other map
        // simply does not install this part.
        if let Some(required)=part["validInMapTag"].as_str(){
            let map=map_data.ok_or("module validInMapTag context not supplied")?;
            let tags=map.get("tags").ok_or("module MapData.tags source missing")?;
            // MapData.tags is a native nullable String: null collections
            // and null members are known nonmatches, not missing context.
            if tags.is_null(){continue;}
            let tags=tags.as_array().ok_or("module MapData.tags must be String[]/null")?;
            if tags.iter().any(|tag|!tag.is_string()&&!tag.is_null()){return Err("module MapData.tags must contain strings/null".into());}
            if !tags.iter().any(|tag|tag.as_str()==Some(required)){continue;}
            part["validInMapTag"]=Value::Null;
        }
        parts.push(part);
    }
    phase["parts"]=json!(parts);
    let mut out=json!({});out[eq["key"].as_str().ok_or("module key missing")?]=json!({"phases":[phase]});Ok(out)
}

fn unlocked(meta:&Value,sc:&SquadChar)->bool{sc.evolve_phase as i64>=meta["unlockEvolvePhase"].as_i64().unwrap_or(i64::MAX)&&sc.level>=meta["unlockLevel"].as_i64().unwrap_or(i64::MAX)}

fn selected<'a>(uniequip:&'a Value,battle:&'a Value,sc:&SquadChar)->Result<(&'a Value,&'a Value),String>{
    let raw=sc.current_equip.as_deref().ok_or("module selection absent")?;
    let eq:Value=serde_json::from_str(raw).or_else(|_|serde_json::from_str(&raw.replace('\'',"\""))).map_err(|_|"module snapshot must contain a key/level object")?;
    let key=eq["key"].as_str().ok_or("module snapshot key missing")?;
    let level=eq["level"].as_i64().filter(|v|*v>0).ok_or("module snapshot level missing or invalid")?;
    let meta=uniequip["equipDict"].get(key).ok_or("module metadata missing")?;
    if meta["charId"].as_str()!=Some(sc.char_id.as_str()){return Err("module owner mismatch".into());}
    let phases=battle[key]["phases"].as_array().ok_or("module battle phases missing")?;
    let mut found=phases.iter().filter(|p|p["equipLevel"].as_i64()==Some(level));
    let phase=found.next().ok_or("module level not defined")?;if found.next().is_some(){return Err("module level ambiguous".into());}
    Ok((meta,phase))
}

#[derive(Default)]
pub struct RuntimePlan {
    pub trait_hosts:Vec<crate::equipment_trait_hosts::Effect>,
    pub parts: Vec<crate::cond::CondPart>,
    pub abilities: Vec<crate::component::CAbility>,
    pub effects: Vec<crate::equipment_runtime::Effect>,
    pub tokens: std::collections::BTreeMap<String,TokenPlan>,
    pub token_hosts:Vec<crate::equipment_token_hosts::Effect>,
    pub mode_plans:Vec<crate::equipment_mode_hosts::Plan>,
}

#[derive(Clone,Debug,Default)]
pub struct TokenPlan {
    pub parts: Vec<crate::cond::CondPart>,
    pub abilities: Vec<crate::component::CAbility>,
    pub effects: Vec<crate::equipment_runtime::Effect>,
    pub token_hosts:Vec<crate::equipment_token_hosts::Effect>,
    pub mode_plans:Vec<crate::equipment_mode_hosts::Plan>,
}

/// [STUB EquipmentData] Each bundle renders its own blackboard namespace.
/// A hidden carrier receives already rendered prose, never another part's keys.
fn mode_part(part:&Value,raw:&Value,fallback:&Value,phase:&Value,sc:&SquadChar,token:bool)->Result<Option<(crate::equipment_mode_hosts::Compiled,Value,String)>,String>{
    let mut prose=crate::equipment_token_hosts::phase_text(phase,sc);
    for key in ["description","upgradeDescription","additionalDescription","overrideDescripton"] {
        if let Some(s)=fallback[key].as_str().filter(|s|!s.is_empty()) {
            let text=crate::skill::render(s,&crate::skill::blackboard(&fallback["blackboard"])).0;
            if !prose.contains(&text){prose.push('；');prose.push_str(&text);}
            break;
        }
    }
    if !prose.contains("集成战略")&&!prose.contains("生息演算"){return Ok(None);}
    let mut candidate=fallback.clone();candidate["blackboard"]=raw["blackboard"].clone();
    candidate["$equipmentGameTag"]=phase["$equipmentGameTag"].clone();
    if let Some(m)=candidate.as_object_mut(){m.remove("$equipmentModeCandidate");m.remove("$equipmentModeProse");}
    if let Some(res)=part["resKey"].as_str(){candidate=crate::equipment_runtime::candidate(&candidate,res);}
    let key=candidate["prefabKey"].as_str().unwrap_or("");
    let objects=crate::opcomp::talent_objects(&candidate,&sc.char_id,key);
    match crate::equipment_mode_hosts::compile(&candidate,&prose,objects,token,phase["$equipmentGameTag"].as_str()) {
        Some(Ok(plan))=>Ok(Some((plan,candidate,prose))),Some(Err(e))=>Err(e),None=>Ok(None),
    }
}

/// [STUB EquipmentData] Literal module clauses feed ordinary conditional
/// modifiers and first-entry status Buffs; TALENT candidates still run through
/// the existing talent compiler for their upgraded penetration/probability.
pub fn runtime_parts(uniequip:&Value,battle:&Value,_c:&Value,sc:&SquadChar)->Result<RuntimePlan,String>{
    runtime_parts_for(uniequip,battle,_c,sc,false)
}
fn runtime_parts_for(uniequip:&Value,battle:&Value,_c:&Value,sc:&SquadChar,token:bool)->Result<RuntimePlan,String>{
    use crate::{cond::{Cond,CondPart},fp::Fp};
    let (meta,phase)=selected(uniequip,battle,sc)?;if !unlocked(meta,sc){return Ok(RuntimePlan::default());}
    let mut out=Vec::new();
    let mut abilities=Vec::new();
    let mut effects=Vec::new();
    let mut token_hosts=Vec::new();
    let mut mode_plans=Vec::new();
    let mut trait_hosts=Vec::new();
    for part in phase["parts"].as_array().ok_or("module parts missing")?{
        if part["isToken"].as_bool().ok_or("module isToken missing")?!=token{continue;}
        if !part["validInGameTag"].is_null()||!part["validInMapTag"].is_null(){return Err("module part context unsupported".into());}
        let target=part["target"].as_str().ok_or("module target missing")?;
        if target=="OVERWRITE_BATTLE_DATA"{crate::equipment_extra_professions::project(part,phase,sc,&mut json!({}))?;continue;}
        if target=="TALENT" {
            let candidates=part["addOrOverrideTalentDataBundle"]["candidates"].as_array().ok_or("module talent candidates missing")?;
            if candidates.is_empty(){return Err(format!("module TALENT {} has no candidate: constant resource host pending",part["resKey"]));}
            let indices:BTreeSet<i64>=candidates.iter().map(|c|c["talentIndex"].as_i64().ok_or("module talentIndex missing")).collect::<Result<_,_>>()?;
            for index in indices {
                let group=json!({"candidates":candidates.iter().filter(|c|c["talentIndex"].as_i64()==Some(index)).cloned().collect::<Vec<_>>()});
                let Some(raw)=crate::optalent::active_candidate(&group,sc.evolve_phase as i64,sc.level,sc.potential_rank) else{continue};
                validate_candidate(raw)?;
                if let Some((compiled,_,_))=mode_part(part,raw,raw,phase,sc,token)?{if !mode_plans.contains(&compiled.plan){mode_plans.push(compiled.plan);}continue;}
                if let Some(result)=crate::equipment_token_hosts::compile(part,raw,phase,_c,sc,phase["$equipmentGameTag"].as_str()) {
                    token_hosts.extend(result?);continue;
                }
                let mut c=crate::equipment_runtime::candidate(raw,part["resKey"].as_str().ok_or("module TALENT resource missing")?);
                c["$equipmentPhaseText"]=json!(crate::equipment_token_hosts::phase_text(phase,sc));
                if c["description"].as_str().is_none_or(str::is_empty){
                    let displays=phase["parts"].as_array().unwrap().iter().filter(|p|p["target"]=="DISPLAY"&&p["isToken"]==part["isToken"]).filter_map(|p|crate::optalent::active_candidate(&p["overrideTraitDataBundle"],sc.evolve_phase as i64,sc.level,sc.potential_rank)).filter_map(|d|d["additionalDescription"].as_str().map(|t|crate::skill::render(t,&crate::skill::blackboard(&d["blackboard"])).0)).collect::<Vec<_>>();
                    if displays.len()==1{c["description"]=json!(displays[0]);}
                }
                if !token {if let Some(parts)=crate::equipment_runtime::literal_parts(&c){out.extend(parts);continue;}}
                if token {
                    let mut family_candidate=c.clone();family_candidate["$equipmentPhaseText"]=json!(crate::equipment_token_hosts::phase_text(phase,sc));
                    if let Some(objects)=crate::opcomp::talent_objects(&family_candidate,&sc.char_id,family_candidate["prefabKey"].as_str().unwrap_or("")){
                        if let Some(result)=crate::equipment_family_hosts::compile(&family_candidate,objects){result?;continue;}
                    }
                    let plan=crate::opcomp::compile_talent(&c,&sc.char_id,index.max(0) as usize,None).ok_or("module token resource absent")??;
                    abilities.extend(plan.abilities);
                }
                if !token{if let Some(effect)=crate::equipment_runtime::guard_birth_discount(&c){effects.push(effect);}}
                if let Some(effect)=crate::equipment_runtime::withdraw_paid_effect(&c){if !effects.contains(&effect){effects.push(effect);}}
                if let Some(duration)=crate::equipment_runtime::first_entry_duration(&c)?{
                    let modes=raw["validModeIndices"].as_array().into_iter().flatten().map(|n|n.as_u64().map(|n|n as u8).ok_or("module first-entry mode invalid")).collect::<Result<Vec<_>,_>>()?;
                    out.push(CondPart::TrembleOnFirstEntry{duration,modes});
                }
            }
            continue;
        }
        if token&&target=="TALENT_DATA_ONLY" {
            let candidates=part["addOrOverrideTalentDataBundle"]["candidates"].as_array().ok_or("module token candidates missing")?;
            let indices:BTreeSet<i64>=candidates.iter().map(|c|c["talentIndex"].as_i64().ok_or("module token talentIndex missing")).collect::<Result<_,_>>()?;
            for index in indices {
                let group=json!({"candidates":candidates.iter().filter(|c|c["talentIndex"].as_i64()==Some(index)).cloned().collect::<Vec<_>>()});
                let Some(c)=crate::optalent::active_candidate(&group,sc.evolve_phase as i64,sc.level,sc.potential_rank)else{continue;};
                if let Some((compiled,_,_))=mode_part(part,c,c,phase,sc,token)?{if !mode_plans.contains(&compiled.plan){mode_plans.push(compiled.plan);}continue;}
                if let Some(result)=crate::equipment_token_hosts::compile(part,c,phase,_c,sc,phase["$equipmentGameTag"].as_str()) {
                    token_hosts.extend(result?);continue;
                }
                if crate::module_runtime_effects::project_placement(c,phase,sc).is_some(){continue;}
                if c["upgradeDescription"].as_str().is_some_and(|s|!s.trim().is_empty())
                    ||crate::skill::blackboard(&c["blackboard"]).keys().any(|k|!matches!(k.as_str(),"max_deck_stack_cnt"|"max_deploy_count"|"duration"|"taunt_level")) {
                    return Err("module token data-only lifecycle host pending".into());
                }
            }
        }
        if matches!(target,"TALENT_DATA_ONLY"|"TRAIT_DATA_ONLY"|"DISPLAY"|"TALENT"){continue;}
        let bundle=match target{"TRAIT"=>&part["overrideTraitDataBundle"],"TALENT"=>&part["addOrOverrideTalentDataBundle"],_=>return Err(format!("module target {target} unsupported"))};
        if bundle["candidates"].as_array().ok_or("module trait candidates missing")?.is_empty(){return Err(format!("module {target} {} has no candidate: constant resource host pending",part["resKey"]));}
        let Some(candidate)=crate::optalent::active_candidate(bundle,sc.evolve_phase as i64,sc.level,sc.potential_rank) else{continue;};
        if !token {if let Some(plan)=trait_part(part,candidate,_c,phase,sc)?{out.extend(plan.parts);trait_hosts.extend(plan.effects);continue;}}
        if let Some((compiled,_,_))=mode_part(part,candidate,candidate,phase,sc,token)?{if !mode_plans.contains(&compiled.plan){mode_plans.push(compiled.plan);}continue;}
        if let Some(result)=crate::equipment_token_hosts::compile(part,candidate,phase,_c,sc,phase["$equipmentGameTag"].as_str()) {
            token_hosts.extend(result?);continue;
        }
        if candidate["blackboard"].as_array().is_none_or(|a|a.iter().any(|v|v["key"].as_str().is_none_or(|k|k.is_empty())||v["value"].as_f64().is_none_or(|n|!n.is_finite()))) {return Err("module runtime blackboard missing/invalid".into());}
        if let Some(parts)=crate::equipment_runtime::literal_parts(candidate){out.extend(parts);continue;}
        if let Some(effect)=crate::equipment_runtime::literal_effect(candidate){effects.push(effect);continue;}
        if let Some(resource)=part["resKey"].as_str(){
            let c=crate::equipment_runtime::candidate(candidate,resource);
            if let Some(Ok(plan))=crate::opcomp::compile_talent(&c,&sc.char_id,0,None){
                abilities.extend(plan.abilities);continue;
            }
        }
        let bb=crate::skill::blackboard(&candidate["blackboard"]);
        let description=candidate["additionalDescription"].as_str().or_else(||candidate["upgradeDescription"].as_str()).unwrap_or("");
        if target=="TRAIT"&&description.contains("攻击时无视敌人")&&bb.len()==1&&bb.contains_key("def_penetrate_fixed"){
            out.push(CondPart::Penetrate{def:Fp::from_data(bb["def_penetrate_fixed"]),res:Fp::ZERO});
        }else if target=="TRAIT"&&description.contains("无视目标")&&description.contains("法术抗性")&&bb.len()==1&&bb.contains_key("magic_resist_penetrate_fixed"){
            out.push(CondPart::Penetrate{def:Fp::ZERO,res:Fp::from_data(bb["magic_resist_penetrate_fixed"])});
        }else{return Err(format!("module {target} effect blackboard unsupported"));}
    }
    Ok(RuntimePlan{parts:out,abilities,effects,tokens:Default::default(),token_hosts,mode_plans,trait_hosts})
}

fn trait_part(part:&Value,candidate:&Value,ch:&Value,phase:&Value,sc:&SquadChar)->Result<Option<crate::equipment_trait_hosts::Plan>,String>{
    let equipped=part["resKey"].as_str().map(|r|crate::equipment_runtime::candidate(candidate,r));
    let objects=equipped.as_ref().and_then(|c|crate::opcomp::talent_objects(c,&sc.char_id,c["prefabKey"].as_str().unwrap_or("")));
    crate::equipment_trait_hosts::compile(candidate,ch,phase,objects,sc.evolve_phase as i64,sc.level,sc.potential_rank).transpose()
}

/// [STUB EquipmentData] Apply the selected, unlocked part to the ordinary
/// character data. DATA_ONLY retains its original prefab; TALENT carries its
/// own resKey. Additional (-1) talents get their own slot, never overwrite #0.
pub fn apply_data_only(uniequip:&Value,battle:&Value,c:&Value,sc:&SquadChar)->Result<Value,String>{
    apply_character(uniequip,battle,c,sc,false)
}
fn apply_character(uniequip:&Value,battle:&Value,c:&Value,sc:&SquadChar,token:bool)->Result<Value,String>{
    let (meta,phase)=selected(uniequip,battle,sc)?;
    if !unlocked(meta,sc){return Ok(c.clone());}
    let mut result=c.clone();
    let mut replaced=BTreeSet::new();
    for part in phase["parts"].as_array().ok_or("module parts missing")? {
        let target=part["target"].as_str().ok_or("module target missing")?;
        if target=="DISPLAY" {continue;}
        if part["isToken"].as_bool().ok_or("module isToken missing")?!=token{continue;}
        validate_context(part)?;
        if target=="OVERWRITE_BATTLE_DATA"{crate::equipment_extra_professions::project(part,phase,sc,&mut result)?;continue;}
        if matches!(target,"TRAIT"|"TRAIT_DATA_ONLY") {
            let trait_candidates=part["overrideTraitDataBundle"]["candidates"].as_array().ok_or("module trait candidates missing")?;
            if target=="TRAIT"&&trait_candidates.is_empty(){
                return Err(format!("module TRAIT {} has no candidate: constant resource host pending",part["resKey"]));
            }
            if let Some(chosen)=crate::optalent::active_candidate(&part["overrideTraitDataBundle"],sc.evolve_phase as i64,sc.level,sc.potential_rank) {
                let mut trait_data=crate::optalent::active_candidate(&result["trait"],sc.evolve_phase as i64,sc.level,sc.potential_rank).cloned().unwrap_or_else(||json!({}));
                merge_blackboard(&mut trait_data,chosen)?;
                trait_data["unlockCondition"]=chosen["unlockCondition"].clone();
                trait_data["requiredPotentialRank"]=chosen["requiredPotentialRank"].clone();
                if let Some(text)=chosen["overrideDescripton"].as_str(){result["description"]=json!(crate::equipment_runtime::literal_trait_base(chosen).unwrap_or_else(||text.to_string()));}
                result["trait"]=json!({"candidates":[trait_data]});
            }
            continue;
        }
        if !matches!(target,"TALENT"|"TALENT_DATA_ONLY"){return Err(format!("module target {target} unsupported"));}
        let candidates=part["addOrOverrideTalentDataBundle"]["candidates"].as_array().ok_or("module talent candidates missing")?;
        if target=="TALENT"&&candidates.is_empty(){return Err(format!("module TALENT {} has no candidate: constant resource host pending",part["resKey"]));}
        let indices:BTreeSet<i64>=candidates.iter().map(|x|x["talentIndex"].as_i64().ok_or("module talentIndex missing")).collect::<Result<_,_>>()?;
        for index in indices {
            let group=json!({"candidates":candidates.iter().filter(|x|x["talentIndex"].as_i64()==Some(index)).cloned().collect::<Vec<_>>()});
            let Some(raw)=crate::optalent::active_candidate(&group,sc.evolve_phase as i64,sc.level,sc.potential_rank) else{continue};
            if crate::module_runtime_wave53_groups::consumed(raw,phase,sc)?{continue;}
            let projected=crate::module_runtime_wave53_groups::project(raw,phase,sc)?;
            let raw=projected.as_ref().unwrap_or(raw);
            validate_candidate(raw)?;
            if target=="TALENT_DATA_ONLY" {if let Some(mask)=crate::module_runtime_effects::project_placement(raw,phase,sc){result["$equipmentBuildableMask"]=json!(mask);continue;}}
            let mut slot=index;
            // [STUB Token talent data] The native token list omits empty
            // talent groups. Explicit prefab identity resolves the table slot
            // before updating it, so an empty earlier group cannot shadow it.
            if token&&target=="TALENT_DATA_ONLY" {
                let active:Vec<_>=result["talents"].as_array().into_iter().flatten().enumerate().filter_map(|(i,t)|crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank).map(|c|(i,c))).collect();
                if let Some(key)=raw["prefabKey"].as_str().filter(|s|*s!="#") {
                    let matches:Vec<_>=active.iter().filter(|(_,c)|c["prefabKey"].as_str().is_some_and(|v|v.trim_end_matches('+')==key.trim_end_matches('+'))).collect();
                    if matches.len()>1{return Err("module token talent prefab ambiguous".into());}
                    if let Some((i,_))=matches.first(){slot=*i as i64;}
                }else if index>=0 {if let Some((i,_))=active.get(index as usize){slot=*i as i64;}}
            }
            // [STUB EquipmentData] DATA_ONLY refines the currently installed
            // candidate, including an earlier resource part in this module.
            let source=&result;
            let base=if slot>=0 {source["talents"].as_array().and_then(|a|a.get(slot as usize)).and_then(|t|crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank)).cloned()}else{None};
            // [STUB EquipmentData/BasicTalent] Native hidden talents may have
            // no display-table slot. A negative index names their authored
            // prefab, not an array index. Seed only when that real prefab exists.
            let hidden_native=target=="TALENT_DATA_ONLY"&&!token&&index<0&&base.is_none()
                &&raw["prefabKey"].as_str().is_some_and(|key|crate::opcomp::data().ops.get(&sc.char_id).is_some_and(|ops|ops.contains_key(key)));
            let hidden_literal=target=="TALENT_DATA_ONLY"&&!token&&index<0&&base.is_none()&&crate::module_runtime_wave54::hidden_data(raw,phase,sc);
            let base=base.or_else(||(hidden_native||hidden_literal).then(||raw.clone()));
            // A module TALENT replaces an original talent only by prefab
            // identity, never by talentIndex: UniEquipUtil.AddEquipTalentData
            // f03120 appends the module TalentData, then
            // BattleDataConverter._ConvertInternal b0b0f0 L892-990 drops only
            // an original TalentData whose prefabKey equals a module talent's
            // prefabKey, and UniEquipUtil.ReplaceTalentPrefab f046a0
            // swaps only a unit talent with that same key,
            // otherwise _DoAddSingleTalent adds the module prefab beside it.
            // A distinct prefab (siege "10" beside "1") keeps both installed.
            let prefab_installed=|key:&str|result["talents"].as_array().into_iter().flatten()
                .filter_map(|t|crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank))
                .any(|c|c["prefabKey"].as_str().is_some_and(|k|k.trim_end_matches('+')==key.trim_end_matches('+')));
            let additional=target=="TALENT"&&!raw["prefabKey"].as_str().is_some_and(prefab_installed);
            if target=="TALENT"&&index>=0&&!additional&&!replaced.insert(index){return Err(format!("module duplicate talent {index}"));}
            let mut chosen=raw.clone();
            if target=="TALENT"&&!additional {
                if let Some(base)=&base {
                    // A new resource owns its key namespace. Carry only an
                    // explicit preceding DATA_ONLY overlay, not stale keys
                    // from an unrelated base resource's blackboard.
                    if base["$equipmentDataOnly"]==true{let mut merged=base.clone();merge_blackboard(&mut merged,raw)?;chosen["blackboard"]=merged["blackboard"].clone();}
                    for key in ["tokenKey","rangeId","name"]{if chosen[key].is_null(){chosen[key]=base[key].clone();}}
                }
            }
            let upgrade=raw["upgradeDescription"].as_str().filter(|s|!s.is_empty());
            if raw["description"].is_null(){chosen["description"]=upgrade.map(|s|json!(s)).or_else(||(!additional).then(||base.as_ref().map(|b|b["description"].clone())).flatten()).unwrap_or(Value::Null);}
            if target=="TALENT_DATA_ONLY" {
                if !part["resKey"].is_null(){return Err("module DATA_ONLY has a resource".into());}
                let base=base.ok_or("module DATA_ONLY target talent missing")?;
                let mirror=base["tokenKey"].is_string()&&chosen["description"].as_str().is_some_and(|s|s.contains("拥有和自己一样的技能"));
                if !mirror&&raw["prefabKey"]!=base["prefabKey"]&&raw["prefabKey"]!="#"&&base["prefabKey"]!="#"
                    &&!(raw["prefabKey"].as_str().zip(base["prefabKey"].as_str()).is_some_and(|(a,b)|a.trim_end_matches('+')==b.trim_end_matches('+'))){return Err("module DATA_ONLY changes prefabKey".into());}
                // '#' is the authored no-prefab replacement marker. Retain
                // the installed resource and merge only the supplied data.
                let description=chosen["description"].clone();
                chosen=base;
                for (k,v) in raw.as_object().ok_or("module candidate invalid")? {
                    // DATA_ONLY null fields leave the existing source token
                    // and range identity intact; supplied data still overrides.
                    if k!="blackboard"&&k!="prefabKey"&&k!="description"&&!v.is_null(){chosen[k]=v.clone();}
                }
                merge_blackboard(&mut chosen,raw)?;
                chosen["description"]=if let Some(s)=description.as_str(){json!(crate::equipment_mode_hosts::active_description(s,phase["$equipmentGameTag"].as_str())?)}else{description};
                chosen["$equipmentDataOnly"]=json!(true);
                if hidden_literal{chosen["$equipmentLiteralPartHandled"]=json!(true);}
            }else{
                let key=part["resKey"].as_str().ok_or("module TALENT resource missing")?;
                if let Some(base)=&base {chosen["$equipmentBaseCandidate"]=base.clone();}
                chosen=crate::equipment_runtime::candidate(&chosen,key);
                if chosen["description"].as_str().is_none_or(str::is_empty) {
                    // Hidden trait carriers declare their text in DISPLAY.
                    let display=phase["parts"].as_array().unwrap().iter().filter(|p|p["target"]=="DISPLAY"||p["target"]=="TRAIT_DATA_ONLY").filter_map(|p|crate::optalent::active_candidate(&p["overrideTraitDataBundle"],sc.evolve_phase as i64,sc.level,sc.potential_rank)).filter_map(|c|c["additionalDescription"].as_str().map(|s|crate::skill::render(s,&crate::skill::blackboard(&c["blackboard"])).0)).collect::<Vec<_>>();
                    if display.len()==1{chosen["description"]=json!(display[0]);}
                }
            }
            if target=="TALENT"&&!token&&crate::equipment_runtime::literal_parts(&chosen).is_some(){chosen["$equipmentLiteralPartHandled"]=json!(true);}
            crate::equipment_wave48_a::normalize_stock(&mut chosen);
            chosen["$equipmentGameTag"]=phase["$equipmentGameTag"].clone();
            chosen["$equipmentMapData"]=phase["$equipmentMapData"].clone();
            chosen["$equipmentPhaseText"]=json!(crate::equipment_token_hosts::phase_text(phase,sc));
            if let Some((_,mode_candidate,prose))=mode_part(part,raw,&chosen,phase,sc,token)? {
                chosen["$equipmentModeCandidate"]=mode_candidate;chosen["$equipmentModeProse"]=json!(prose);
            }
            if target=="TALENT" {
                if let Some(result)=crate::equipment_token_hosts::compile(part,&chosen,phase,c,sc,phase["$equipmentGameTag"].as_str()) {
                    result?;chosen["$equipmentTokenPartHandled"]=json!(true);
                }
            }
            let talents=result["talents"].as_array_mut().ok_or("module owner talents missing")?;
            if target=="TALENT"&&(index<0||additional)||hidden_native||hidden_literal {talents.push(json!({"candidates":[chosen]}));}
            else {*talents.get_mut(slot as usize).ok_or("module target talent missing")?=json!({"candidates":[chosen]});}
        }
    }
    // [STUB PassiveBuffAbility/GlobalAuraAbility] Validate the complete trait
    // host before projecting its already-supported ordinary description. The
    // runtime still receives the original resource and the actual new BB.
    if !token {
        let mut defender_count=false;
        for part in phase["parts"].as_array().unwrap().iter().filter(|p|matches!(p["target"].as_str(),Some("TRAIT"|"TRAIT_DATA_ONLY"))&&p["isToken"]==false){
            if let Some(candidate)=crate::optalent::active_candidate(&part["overrideTraitDataBundle"],sc.evolve_phase as i64,sc.level,sc.potential_rank){
                if let Some(plan)=trait_part(part,candidate,&result,phase,sc)?{
                    if let Some(text)=plan.ordinary_description{result["description"]=json!(text);}
                    defender_count|=plan.effects.iter().any(|e|matches!(e,crate::equipment_trait_hosts::Effect::DefenderCount{..}));
                }
            }
        }
        if defender_count {for talent in result["talents"].as_array_mut().into_iter().flatten(){for candidate in talent["candidates"].as_array_mut().into_iter().flatten(){
            if let Some(ordinary)=crate::equipment_trait_hosts::ordinary_talent(candidate){*candidate=ordinary;}
        }}}
    }
    if !token {crate::equipment_wave48_a::project_traits(&mut result,phase,sc)?;crate::equipment_wave48_c::project_traits(&mut result,phase,sc)?;crate::module_runtime_wave53_talents::project_supplements(&mut result,sc)?;}
    Ok(result)
}
fn validate_context(part:&Value)->Result<(),String>{
    if part["isToken"].as_bool().is_none(){return Err("module isToken missing".into());}
    for tag in ["validInGameTag","validInMapTag"]{if !part[tag].is_null(){return Err(format!("module {tag} context not supplied"));}}
    Ok(())
}
fn validate_candidate(c:&Value)->Result<(),String>{
    if c["validModeIndices"].as_array().is_some_and(|a|a.iter().any(|v|v.as_u64().is_none_or(|v|v>u8::MAX as u64))){
        return Err("module candidate mode indices invalid".into());
    }
    if c["unlockCondition"]["phase"].as_i64().is_none()
        || c["unlockCondition"]["level"].as_i64().is_none_or(|n|n<1)
        || c["requiredPotentialRank"].as_i64().is_none_or(|n|n<0){
        return Err("module candidate unlock conditions invalid".into());
    }
    let bb=c["blackboard"].as_array().ok_or("module blackboard missing")?;
    if bb.iter().any(|v|v["key"].as_str().is_none_or(str::is_empty)||v["value"].as_f64().is_none_or(|v|!v.is_finite())){return Err("module blackboard invalid".into());}
    Ok(())
}
fn merge_blackboard(dst:&mut Value,src:&Value)->Result<(),String>{
    validate_candidate(src)?;
    let mut bb=dst["blackboard"].as_array().cloned().unwrap_or_default();
    for e in src["blackboard"].as_array().unwrap(){if let Some(old)=bb.iter_mut().find(|x|x["key"]==e["key"]){*old=e.clone();}else{bb.push(e.clone());}}
    dst["blackboard"]=json!(bb);Ok(())
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn token_additions_are_flat_and_never_replace_the_original_table() {
        let c=json!({"phases":[{"attributesKeyFrames":[{"data":{"maxHp":100,"cost":5,"maxDeckStackCnt":4}}]}]});
        let out=token_attributes(&c,&json!([{"key":"max_hp","value":150},{"key":"cost","value":-2},{"key":"max_deck_stack_cnt","value":3}])).unwrap();
        assert_eq!(out["phases"][0]["attributesKeyFrames"][0]["data"],json!({"maxHp":250.0,"cost":3.0,"maxDeckStackCnt":7}));
        assert_eq!(c["phases"][0]["attributesKeyFrames"][0]["data"]["maxHp"],100);
        assert!(token_attributes(&c,&json!([{"key":"unknown","value":1}])).is_err());
        assert_eq!(token_attributes(&c,&Value::Null).unwrap(),c);
    }
    #[test]
    fn data_only_placeholder_refines_the_selected_resource_without_erasing_its_board() {
        let (u,mut b)=tables();
        let cand=json!({"talentIndex":0,"prefabKey":"1","unlockCondition":{"phase":2,"level":60},"requiredPotentialRank":0,"description":"base","blackboard":[{"key":"atk","value":0.1}],"isHideTalent":false});
        let c=json!({"talents":[{"candidates":[cand.clone()]}]});
        let part=|target:&str,res:Value,cand:Value|json!({"target":target,"resKey":res,"isToken":false,"validInGameTag":null,"validInMapTag":null,"addOrOverrideTalentDataBundle":{"candidates":[cand]}});
        let mut upgrade=cand.clone();upgrade["prefabKey"]=json!("#");upgrade["description"]=Value::Null;upgrade["upgradeDescription"]=json!("upgraded");upgrade["blackboard"]=json!([{"key":"def","value":0.2}]);
        let mut resource=cand;resource["description"]=Value::Null;resource["upgradeDescription"]=json!("");
        let a=part("TALENT",json!("selected_resource"),resource);let z=part("TALENT_DATA_ONLY",Value::Null,upgrade);
        for parts in [vec![a.clone(),z.clone()],vec![z.clone(),a.clone()]] {
            b["module_test"]["phases"][0]["parts"]=json!(parts);
            let out=apply_data_only(&u,&b,&c,&sc()).unwrap();let selected=&out["talents"][0]["candidates"][0];
            assert_eq!(selected["$equipmentResource"],"selected_resource");assert_eq!(selected["prefabKey"],"1");assert_eq!(selected["description"],"upgraded");
            assert_eq!(crate::skill::blackboard(&selected["blackboard"]),[("atk".into(),0.1),("def".into(),0.2)].into_iter().collect());
        }
    }
    #[test]
    fn token_data_only_resolves_the_real_prefab_slot_past_empty_groups() {
        let (u,mut b)=tables();
        let candidate=json!({"talentIndex":0,"prefabKey":"2","unlockCondition":{"phase":2,"level":60},"requiredPotentialRank":0,"description":null,"upgradeDescription":"","blackboard":[{"key":"prob","value":0.4}]});
        b["module_test"]["phases"][0]["parts"]=json!([{"target":"TALENT_DATA_ONLY","resKey":null,"isToken":true,"validInGameTag":null,"validInMapTag":null,"addOrOverrideTalentDataBundle":{"candidates":[candidate]}}]);
        let c=json!({"talents":[{"candidates":[]},{"candidates":[{"prefabKey":"2","description":"ordinary token","unlockCondition":{"phase":0,"level":1},"requiredPotentialRank":0,"blackboard":[{"key":"prob","value":0.3}]}]}]});
        let out=apply_character(&u,&b,&c,&sc(),true).unwrap();
        assert_eq!(out["talents"][0]["candidates"],json!([]));
        assert_eq!(out["talents"][1]["candidates"][0]["blackboard"][0]["value"],0.4);
        assert_eq!(out["talents"].as_array().unwrap().len(),2);
    }
    fn sc()->SquadChar{serde_json::from_value(json!({"charId":"char_test","evolvePhase":2,"level":60,"currentEquip":"{\"key\":\"module_test\",\"level\":1}"})).unwrap()}
    fn tables()->(Value,Value){(
        json!({"equipDict":{"module_test":{"charId":"char_test","unlockEvolvePhase":2,"unlockLevel":60}}}),
        json!({"module_test":{"phases":[{"equipLevel":1,"parts":[{"target":"TALENT","isToken":false,"validInGameTag":"roguelike","validInMapTag":null}]}]}}))}

    #[test]
    fn hidden_resource_sharing_an_index_does_not_erase_the_base_upgrade() {
        let (u,mut b)=tables();
        let condition=json!({"phase":2,"level":60});
        let base=json!({"description":"防御力+10%","prefabKey":"1","unlockCondition":condition,"requiredPotentialRank":0,"blackboard":[{"key":"def","value":0.1}]});
        let ch=json!({"talents":[{"candidates":[base]}]});
        let mut hidden=json!({"target":"TALENT","resKey":"independent_resource","isToken":false,"validInGameTag":null,"validInMapTag":null,"addOrOverrideTalentDataBundle":{"candidates":[{"talentIndex":0,"isHideTalent":true,"prefabKey":"10","description":null,"upgradeDescription":"","unlockCondition":condition,"requiredPotentialRank":0,"blackboard":[{"key":"hp_ratio","value":0.5},{"key":"damage_resistance","value":0.25}]}]}});
        let mut normal=hidden.clone();normal["target"]=json!("TALENT_DATA_ONLY");normal["resKey"]=Value::Null;
        let c=&mut normal["addOrOverrideTalentDataBundle"]["candidates"][0];c["isHideTalent"]=json!(false);c["prefabKey"]=json!("1");c["upgradeDescription"]=json!("防御力+18%");c["blackboard"]=json!([{"key":"def","value":0.18}]);
        for parts in [vec![hidden.clone(),normal.clone()],vec![normal.clone(),hidden.clone()]] {
            b["module_test"]["phases"][0]["parts"]=json!(parts);
            let out=apply_data_only(&u,&b,&ch,&sc()).unwrap();
            assert_eq!(out["talents"].as_array().unwrap().len(),2);
            assert_eq!(out["talents"][0]["candidates"][0]["description"],"防御力+18%");
            assert_eq!(out["talents"][1]["candidates"][0]["$equipmentResource"],"independent_resource");
            assert!(out["talents"][1]["candidates"][0]["description"].is_null());
        }
        hidden["isToken"]=json!(true);
        b["module_test"]["phases"][0]["parts"]=json!([hidden]);
        assert_eq!(apply_data_only(&u,&b,&ch,&sc()).unwrap(),ch);
        let token=apply_character(&u,&b,&ch,&sc(),true).unwrap();
        assert_eq!(token["talents"][1]["candidates"][0]["$equipmentResource"],"independent_resource");
    }
    #[test]
    fn game_context_selects_parts_and_never_guesses_missing_context(){
        let (u,b)=tables();let sc=sc();
        assert!(context_battle(&u,&b,&sc,None,None).is_err());
        assert_eq!(context_battle(&u,&b,&sc,Some("roguelike"),None).unwrap()["module_test"]["phases"][0]["parts"].as_array().unwrap().len(),1);
        assert_eq!(context_battle(&u,&b,&sc,Some("sandbox"),None).unwrap()["module_test"]["phases"][0]["parts"],json!([]));
        let mut locked=sc;locked.level=59;
        assert!(context_battle(&u,&b,&locked,None,None).is_ok());
    }
    #[test]
    fn map_context_filters_exact_tags_and_refuses_unknown_context(){
        let (u,mut b)=tables();let sc=sc();
        b["module_test"]["phases"][0]["parts"][0]["validInMapTag"]=json!("rogue_6");
        assert!(context_battle(&u,&b,&sc,Some("roguelike"),None).is_err());
        let other=json!({"tags":["rogue_5"]});
        let matching=json!({"tags":["rogue_6"]});
        assert_eq!(context_battle(&u,&b,&sc,Some("roguelike"),Some(&other)).unwrap()["module_test"]["phases"][0]["parts"],json!([]));
        let result=context_battle(&u,&b,&sc,Some("roguelike"),Some(&matching)).unwrap();
        assert_eq!(result["module_test"]["phases"][0]["parts"].as_array().unwrap().len(),1);
        assert!(result["module_test"]["phases"][0]["parts"][0]["validInMapTag"].is_null());
        assert!(context_battle(&u,&b,&sc,Some("roguelike"),Some(&json!({}))).is_err());
        assert_eq!(context_battle(&u,&b,&sc,Some("roguelike"),Some(&json!({"tags":null}))).unwrap()["module_test"]["phases"][0]["parts"],json!([]));
        assert_eq!(context_battle(&u,&b,&sc,Some("roguelike"),Some(&json!({"tags":[null,"rogue_6"]}))).unwrap()["module_test"]["phases"][0]["parts"].as_array().unwrap().len(),1);
    }
    #[test]
    fn trait_override_merges_board_without_erasing_unchanged_operands(){
        let mut dst=json!({"blackboard":[{"key":"base","value":3.0},{"key":"scale","value":0.5}]});
        merge_blackboard(&mut dst,&json!({"unlockCondition":{"phase":2,"level":60},"requiredPotentialRank":0,"blackboard":[{"key":"scale","value":0.6}]})).unwrap();
        assert_eq!(crate::skill::blackboard(&dst["blackboard"])["base"],3.0);
        assert_eq!(crate::skill::blackboard(&dst["blackboard"])["scale"],0.6);
    }
    #[test]
    fn resource_parts_without_data_do_not_disappear_as_success(){
        let (u,mut b)=tables();
        let part=&mut b["module_test"]["phases"][0]["parts"][0];
        part["validInGameTag"]=Value::Null;part["resKey"]=json!("constant_effect");
        part["addOrOverrideTalentDataBundle"]=json!({"candidates":[]});
        let _=part;
        assert!(apply_data_only(&u,&b,&json!({"talents":[]}),&sc()).unwrap_err().contains("constant resource host pending"));
        let part=&mut b["module_test"]["phases"][0]["parts"][0];
        part["target"]=json!("TRAIT");part["overrideTraitDataBundle"]=json!({"candidates":[]});
        assert!(apply_data_only(&u,&b,&json!({"talents":[]}),&sc()).is_err());
        assert!(runtime_parts(&u,&b,&json!({"talents":[]}),&sc()).is_err());
    }
}
