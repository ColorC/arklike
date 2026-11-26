//! [STUB BlockedSelector] Written melee effects use the current blocking
//! relationship, never a nearby unit substituted for a missing blocker.
use crate::{component::CRange, prefab::Comp, selector_runtime::SelectorSpec};
pub(crate) fn blocked_selector(c: &Comp) -> Result<SelectorSpec, String> {
    let max = c.opts.get("_maxTargetNum").and_then(|v|v.as_i64()).ok_or("BlockedSelector maximum source missing")?;
    if max < -1 {return Err("BlockedSelector invalid maximum".into());}
    Ok(SelectorSpec {fixed_grid:None,class:c.class.clone(),range:CRange::Global,
        range_path:c.path.clone(),self_only:false,host_only:false,tile_only:false,
        side:1,motion:0,category:7,ignore_target_free:false,force_ignore_camouflage:false,target_free_exempt:0,
        ignore_ally_target_free:false,ignore_heal_free:false,ignore_motion:false,
        exclude_owner:true,filter:Default::default(),post:0,max:if max<0{usize::MAX}else{max as usize},
        secondary:None,height:None,block_cnt_limit:None,post_class:None})
}

/// [STUB AbilityStandard] Cast event buffs are registered lazily. Their
/// authored area grids must be available before the first event is emitted.
pub(crate) fn casting_ranges(plan:&crate::enemy_casting_buff::Plan,ids:&mut std::collections::BTreeSet<String>){
    let mut add=|buff:&crate::component::CBuff|if let Some(g)=&buff.graph{ids.extend(g.range_ids());};
    for buff in &plan.active{add(buff);}
    for behaviour in &plan.during{for buff in &behaviour.buffs{add(buff);}}
    for (_,_,buffs) in &plan.events{for buff in buffs{add(buff);}}
    for (_,_,buffs) in &plan.after_affect{for buff in buffs{add(buff);}}
    if let Some(extra)=&plan.extra{ids.extend(extra.range_ids());}
    for child in &plan.children{casting_ranges(child,ids);}
}

use crate::{component::{CAbility,CBuff,CKind,CompPlan},data::EnemyTemplate,prefab::EnemyPrefab};
/// [STUB ExtraAbilities] Explicit references share ordinary ability entries;
/// the event Buff is admitted only after every referenced producer exists.
pub(crate) fn extras_ready(p:&EnemyPrefab,c:&Comp,out:&CompPlan)->bool{
    if !c.opts.contains_key("_useExtraAbilitySignal")||c.opt_i64("_useExtraAbilitySignal")!=0{return false;}
    c.opts.get("_abilities").and_then(|v|v.as_array()).is_some_and(|refs|refs.iter().all(|r|{
        r["$ref"].as_str().and_then(|r|r.rsplit_once('#')).is_some_and(|(path,class)|
            p.at(path).any(|a|a.class==class)&&out.abilities.iter().any(|a|a.path==path&&a.class==class&&!matches!(a.kind,CKind::Dormant)))
    }))
}
fn mode(p:&EnemyPrefab,path:&str)->Option<u8>{
    p.comps.iter().find(|c|c.kind=="unit")?.opts.get("_modes")?.as_array()?.iter().position(|r|
        r["$ref"].as_str().and_then(|r|r.rsplit_once('#')).is_some_and(|(m,_)|path==m||path.starts_with(&format!("{m}/")))).map(|m|m as u8)
}
fn ability(p:&EnemyPrefab,a:&Comp,kind:CKind)->CAbility{
    CAbility{skill_inactive:false,toggle_group:None,alias:a.path.rsplit('/').next().unwrap_or("").into(),selector:None,
        path:a.path.clone(),class:a.class.clone(),kind,talent:true,mode:mode(p,&a.path)}
}
/// [STUB Talent.GenerateAttackBlackboard/PassiveAttachmentAbility] Reuse the
/// ordinary owner-passive and hit-attachment paths. Binding requires all
/// actual BuffData to compile; a data carrier cannot cover unread attack keys.
pub(crate) fn bind(t:&EnemyTemplate,p:&EnemyPrefab,out:&mut CompPlan){
    for a in p.comps.iter().filter(|a|a.class=="PassiveAttachmentAbility"){
        if out.abilities.iter().any(|old|old.path==a.path&&matches!(old.kind,CKind::AttachOnHit{..})){continue;}
        let result=(||->Result<(Vec<CBuff>,Vec<CBuff>),String>{
            if ["_targetValidator","_probKey","_targetFamilyMask","_additiveActiveBuffs","_buffs"].iter().any(|k|!a.opts.contains_key(*k)){
                return Err("attachment serialized options/BuffData missing".into());
            }
            if a.opts.get("_targetValidator").is_some_and(|v|!v.is_null())||!a.opt_str("_probKey").is_empty()
                ||!matches!(a.opt_i64("_targetFamilyMask"),1|3){return Err("attachment validator/probability/family requires its Host".into());}
            let board=crate::enemy_casting_buff::board(t,&a.path);
            let bb=|key:&str|board.iter().find(|(k,_)|k.eq_ignore_ascii_case(key)).map(|(_,v)|*v);
            let _strings=crate::component::AbilityBbStr::set(crate::enemy_casting_buff::board_strings(t,&a.path));
            let bind=|key:&str|a.buffs.get(key).into_iter().flatten().map(|b|crate::enemy_casting_buff::bind_literal(b,&bb,true,true)).filter_map(Result::transpose).collect::<Result<Vec<_>,_>>();
            Ok((bind("_buffs")?,bind("_additiveActiveBuffs")?))
        })();
        match result{
            Ok((own,hit))=>{
                out.attachment_families.insert(a.path.clone(),a.opt_i64("_targetFamilyMask")as u8);
                if !own.is_empty(){out.abilities.push(ability(p,a,CKind::Passive{buffs:own}));}
                out.abilities.push(ability(p,a,CKind::AttachOnHit{buffs:hit,gate:None}));
                out.refused.retain(|r|!r.starts_with(&format!("{}:PassiveAttachmentAbility (",a.path)));
                if let Some(tc)=p.at(&a.path).find(|c|c.kind=="talent"){
                    let family=tc.opt_str("_overwriteTalentKey");let family=if family.is_empty(){a.path.rsplit('/').next().unwrap_or("")}else{family};
                    out.owned_families.insert(family.to_ascii_lowercase());
                }
            },
            Err(why)=>out.refused.push(format!("{}:PassiveAttachmentAbility ({why})",a.path))
        }
    }
    // [STUB Talent.GenerateAttackBlackboard] String range IDs are read by
    // the same attack Buff graph as numeric scales. Account the real bound
    // area, instead of requiring a numeric GetFloat read for a string key.
    for a in &out.abilities {
        let ranges=a.kind.buffs().iter().filter_map(|b|b.graph.as_ref()).flat_map(|g|g.range_ids()).collect::<Vec<_>>();
        let mi=a.mode.map(usize::from).or_else(||mode(p,&a.path).map(usize::from)).unwrap_or(0);
        for tc in p.comps.iter().filter(|c|c.kind=="talent"&&crate::enemy_owner_buff_hosts::talent_in_mode(c,mi)){
            let family=tc.opt_str("_overwriteTalentKey");let family=if family.is_empty(){tc.path.rsplit('/').next().unwrap_or("")}else{family};
            let prefix=format!("{}.attack@",family.to_ascii_lowercase());
            out.consumed_keys.extend(t.talent_bb.iter().filter(|(k,_,v)|k.to_ascii_lowercase().starts_with(&prefix)&&k.to_ascii_lowercase().ends_with("range_id")&&v.as_ref().is_some_and(|v|ranges.contains(v))).map(|(k,_,_)|k.clone()));
        }
    }
    for tc in p.comps.iter().filter(|c|c.kind=="talent"){
        let Some(a)=p.at(&tc.path).find(|c|c.class=="EmptyAbility")else{continue;};
        if out.abilities.iter().any(|old|old.path==a.path){continue;}
        let family=tc.opt_str("_overwriteTalentKey");let family=if family.is_empty(){a.path.rsplit('/').next().unwrap_or("")}else{family};
        let prefix=format!("{}.attack@",family.to_ascii_lowercase());
        let keys=t.talent_bb.iter().filter(|(k,_,_)|k.to_ascii_lowercase().starts_with(&prefix)).collect::<Vec<_>>();
        if keys.is_empty()||keys.iter().any(|(k,_,_)|!out.consumed_keys.contains(k)){continue;}
        if ["_applyTalentScale","_scaleCertainKeyFlag","_applyBlackboardBySkill","_applyStrBlackboardBySkill"].iter().any(|k|tc.opt_i64(k)!=0){continue;}
        out.abilities.push(ability(p,a,CKind::Dormant));
        out.refused.retain(|r|!r.starts_with(&format!("{}:EmptyAbility (Talent _attackBlackboardModeIndex ",a.path)));
    }
}
