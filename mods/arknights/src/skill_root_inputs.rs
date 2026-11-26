//! Original primary ActiveBuff component graph, including sibling behaviours.
use crate::prefab::{Comp,TemplateInfo};
use serde_json::Value;
use std::{collections::BTreeMap,sync::OnceLock};

struct Inputs { components:BTreeMap<String,Vec<Comp>>, templates:BTreeMap<String,TemplateInfo> }
fn inputs()->&'static Inputs {
    static DATA:OnceLock<Inputs>=OnceLock::new();
    DATA.get_or_init(||{
        let raw:Value=serde_json::from_str(crate::rule_data_str!("skill_root_inputs.json")).expect("original skill root inputs");
        let components=raw["entries"].as_object().unwrap().iter().map(|(key,e)|{
            let comps=e["components"].as_array().unwrap().iter().filter(|c|{
                let class=c["class"].as_str().unwrap();
                !crate::component::is_presentation(class)
            }).map(crate::prefab::comp_of).collect();
            (key.clone(),comps)
        }).collect();
        let templates=raw["templates"].as_object().unwrap().iter().map(|(key,t)|{
            let mut kinds=Vec::new();crate::prefab::node_kinds(&t["eventToActions"],&mut kinds);
            (key.clone(),TemplateInfo{kinds,body:Some(t.clone()),on_event_priority:t.get("onEventPriority").cloned()})
        }).collect();
        Inputs{components,templates}
    })
}
pub(crate) fn components(key:&str)->Option<&'static [Comp]>{inputs().components.get(key).map(Vec::as_slice)}
pub(crate) fn template(key:&str)->Option<&'static TemplateInfo>{inputs().templates.get(key)}

/// Preserve actual returned Buff identities for WaitWhileBuffs. This bridge
/// handles attribute-free root Buffs; attribute-bearing literal routes still
/// need their effect ownership migrated before they can share the bridge.
pub(crate) fn bind_early_root_buffs(plan:&mut crate::opskill::SkillPlan,prefab:&str,level:&Value)->Result<(),String>{
    let Some(input)=crate::opskill::active_buff_cast_asset(prefab)?else{return Ok(());};
    // ActiveBuff's false branch yields FixedUpdate directly; it never enters
    // the WaitWhileBuffs return-pointer consumer (f6d6b0/f6d010). Requiring
    // that branch's Buff ownership for the direct yield made otherwise valid
    // literal owners fail eagerly, including unselected mode compilers.
    if !crate::active_buff_wait::original_bool(input,"_waitForCasting")?
        || !crate::active_buff_wait::original_bool(input,"_checkBuffEarlyFinish")? {return Ok(());}
    let board=crate::active_buff_lifetime::initialized_skill_board(level)?;
    let bb=crate::skill::blackboard(&board);
    let mut pending=Vec::new();
    for raw in input.buffs.as_array().ok_or("original ActiveBuff BuffData[] missing")?{
        let key=raw["buffKey"].as_str().ok_or("root buff key missing")?;
        if plan.buffs.iter().any(|b|b.key==key){continue;}
        let mods=raw["attributes"]["attributeModifiers"].as_array().ok_or_else(||format!("ActiveBuff early root {key}: attribute modifiers missing"))?;
        let identity_only=!mods.is_empty();
        if identity_only {
            // C33: the literal route (prefab_active_buff.rs) owns the
            // modifiers of every `_buffs` entry (it reads the same
            // blackboard-loaded values into its carrier). With a single
            // BuffData its carrier already takes this root's key, override
            // group and life (active_buff_native_identity), so no second
            // instance is added. With several, the root keeps its identity
            // and lifetime for WaitWhileBuffs as an identity-only Buff; its
            // template must be one the literal route also owns: `empty`, or
            // a `switch_mode*` template entered by prefab_other_ak::bind.
            // Anything else (a skill-specific template body) stays refused.
            let literal=plan.active_buff_text.is_some();
            let loaded=mods.iter().all(|m|m["loadFromBlackboard"].as_i64()==Some(1)&&m["fetchBaseValueFromSourceEntity"].as_i64()==Some(0));
            let single=input.buffs.as_array().is_some_and(|v|v.len()==1);
            let template=raw["templateKey"].as_str().unwrap_or("");
            if literal&&loaded&&single {continue;}
            if !(literal&&loaded&&(template=="empty"||template.starts_with("switch_mode"))){
                return Err(format!("ActiveBuff early root {key}: attribute ownership Host pending"));
            }
        }
        let stripped;
        let raw=if identity_only {
            let mut r=raw.clone();
            r["attributes"]["attributeModifiers"]=Value::Array(Vec::new());
            r["templateKey"]=Value::from("empty");
            stripped=r;&stripped
        } else {raw};
        let source=crate::prefab::buff_of(raw);
        if let Some(mut b)=crate::component::bind_buff(&source,&|k|bb.get(&k.to_ascii_lowercase()).copied(),false,true)?{
            if !source.strip_bb {crate::opskill::retain_level_blackboard(&mut b,&bb);}
            pending.push(b);
        }
    }
    plan.buffs.extend(pending);
    Ok(())
}

/// The newly supported sibling graph. Other original graphs retain their
/// existing compiler routes, or explicitly refuse there; no class is dropped.
pub(crate) fn channel_components(key:&str)->Option<&'static [Comp]>{
    let comps=components(key)?;
    if !comps.iter().any(|c|c.class=="ThreePartChannelingAnimation"){return None;}
    if comps.iter().filter(|c|c.kind=="skill").count()!=1
        ||!comps.iter().any(|c|c.class=="CastSkill"){return None;}
    Some(comps)
}

/// SkillSubTalents._AssignSubTalents d85f20: a child without selected
/// TalentData is invalid. Skill-prefixed pairs override the selected board.
pub(crate) fn assign_subtalents(template:&mut crate::data::OperatorTemplate,c:&Value,sc:&crate::snapshot::SquadChar)->Result<(),String>{
    let Some(def)=template.skill.as_ref()else{return Ok(());};
    let Some(plan)=def.prefab.as_ref()else{return Ok(());};
    if plan.sub_talent_comps.is_empty(){return Ok(());}
    let original=plan.sub_talent_comps.clone();
    let board=def.native_blackboard.as_ref().map_err(Clone::clone)?;
    let mut abilities=Vec::new();
    for talent in original.iter().filter(|c|c.kind=="talent"){
        if talent.class!="ConstrainedTalent"{return Err(format!("SkillSubTalents child {} Host pending",talent.class));}
        let key=talent.opt_str("_overwriteTalentKey");
        let key=if key.is_empty(){talent.path.rsplit('/').next().ok_or("subtalent object name missing")?}else{key};
        let candidate=c["talents"].as_array().into_iter().flatten().filter_map(|t|crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank))
            .find(|t|t["prefabKey"].as_str()==Some(key));
        let Some(candidate)=candidate else{continue;};
        for (key,value) in &talent.opts {
            if key=="_overwriteTalentKey" {continue;}
            if matches!(key.as_str(),"_defaultModeIndex"|"_attackBlackboardModeIndex")&&value.as_i64()==Some(-1){continue;}
            return Err(format!("ConstrainedTalent {key} Host pending"));
        }
        let mut bb=crate::skill::blackboard(&candidate["blackboard"]);
        for pair in board.as_array().ok_or("initialized skill board missing")?{
            let name=pair["key"].as_str().ok_or("skill pair key missing")?;
            if let Some(k)=name.to_ascii_lowercase().strip_prefix("talent@"){
                bb.insert(k.to_string(),pair["value"].as_f64().ok_or("subtalent numeric board value missing")?);
            }
        }
        let p=crate::prefab::EnemyPrefab{comps:original.iter().filter(|c|c.path==talent.path||c.path.starts_with(&format!("{}/",talent.path))).cloned().collect(),..Default::default()};
        for component in &p.comps {
            match component.class.as_str(){
                "ConstrainedTalent"|"TargetValidator"=>{},
                "GlobalAuraAbility"=>{
                    let kind=crate::component::bind_global_aura(&p,component,&|k|bb.get(&k.to_ascii_lowercase()).copied(),false,true)?;
                    abilities.push(crate::component::CAbility{path:component.path.clone(),class:component.class.clone(),kind,talent:true,skill_inactive:false,toggle_group:None,alias:String::new(),selector:None,mode:None});
                },
                class=>return Err(format!("SkillSubTalents component {class} Host pending")),
            }
        }
    }
    let start=template.comp_talents.len();
    template.comp_talents.extend(abilities);
    let plan=std::sync::Arc::make_mut(template.skill.as_mut().unwrap().prefab.as_mut().unwrap());
    plan.sub_talent_indices=(start..template.comp_talents.len()).collect();
    Ok(())
}
