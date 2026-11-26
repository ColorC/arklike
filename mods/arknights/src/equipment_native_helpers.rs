//! [STUB GlobalAuraAbility/PassiveAttachmentAbility/CheckCharacterGroupTag]
//! Literal module helper clauses. Resource objects select the shared event
//! family; the selected candidate board supplies every numerical operand.
use crate::{data::GameData, equipment_talent_hosts::{Kind as Host,Plan},fp::Fp,opcomp::TalentObjs,skill::{blackboard,render}};
use serde_json::Value;
use std::{collections::{BTreeMap,BTreeSet},sync::OnceLock};

#[derive(Clone,Debug)]
pub enum Kind {
    BurningAttack { attack:Fp,life:Fp,exclude_reborning:bool },
    HitCold { chance:f64,life:Fp },
    HitBurnElement { scale:Fp },
    RangeHp { value:Fp },
    AttackTargets { count:usize },
    LowBarrier { hp:Fp,scale:Fp },
}
fn f(v:f64)->Fp{Fp::from_data(v)}
fn n(v:f64)->String{format!("{v:.4}").trim_end_matches('0').trim_end_matches('.').into()}
fn templates()->&'static BTreeMap<String,Value>{
    static T:OnceLock<BTreeMap<String,Value>>=OnceLock::new();
    T.get_or_init(||serde_json::from_str(crate::rule_data_str!("equipment_templates.json")).expect("module helper templates"))
}
fn bindings()->&'static BTreeMap<String,Vec<Value>>{
    static B:OnceLock<BTreeMap<String,Vec<Value>>>=OnceLock::new();
    B.get_or_init(||serde_json::from_str(crate::rule_data_str!("equipment_bindings.json")).expect("selected equipment bindings"))
}
fn attachment_contract(c:&Value,o:&TalentObjs,prob_key:&str)->Result<(),String>{
    let key=c["$equipmentResource"].as_str().ok_or("attachment resource absent")?;
    let entries=bindings().get(key).ok_or("attachment raw options absent")?;
    let mut attachments=entries.iter().filter(|e|e["class"]=="PassiveAttachmentAbility");
    let a=attachments.next().ok_or("PassiveAttachmentAbility raw source absent")?;
    if attachments.next().is_some(){return Err("multiple native attachments unsupported".into());}
    let f=&a["fields"];
    // DoAttach registers this full five-family mask with the
    // Entity's ability attachments, not with Modifier.SourceAttackType.
    // Null validator means the actual ability's accepted hit target; a
    // changed selector/validator or partial family set needs its own binder.
    if f["_targetFamilyMask"].as_i64()!=Some(31)||!f.get("_targetValidator").is_some_and(Value::is_null)||!f.get("_selector").is_some_and(Value::is_null)||f["_probKey"].as_str()!=Some(prob_key)||!f["_buffs"].as_array().is_some_and(Vec::is_empty){
        return Err("PassiveAttachmentAbility family31/probability/target contract unsupported".into());
    }
    if !o.comps.iter().any(|a|a.class=="PassiveAttachmentAbility"&&a.opt_i64("_targetFamilyMask")==31&&a.opt_str("_probKey")==prob_key){return Err("PassiveAttachmentAbility converted options disagree".into());}
    Ok(())
}
fn has_node(v:&Value,name:&str)->bool{
    match v{Value::Object(m)=>m.get("$type").and_then(Value::as_str).is_some_and(|s|s.split(',').next().unwrap_or("").ends_with(&format!("+{name}")))||m.values().any(|v|has_node(v,name)),Value::Array(a)=>a.iter().any(|v|has_node(v,name)),_=>false}
}
fn template_node(o:&TalentObjs,event:&str,node:&str)->bool{
    o.comps.iter().flat_map(|c|c.buffs.values().flatten()).any(|b|templates().get(&b.template).is_some_and(|t|has_node(&t["eventToActions"][event],node)))
}
fn barrier_card_scope(o:&TalentObjs)->bool{
    let marker=o.comps.iter().flat_map(|c|c.buffs.get("_buffs").into_iter().flatten()).filter_map(|b|templates().get(&b.template)).any(|t|{
        let Some(a)=t["eventToActions"]["ON_BUFF_START"].as_array()else{return false;};
        let check=a.iter().find(|v|has_node(v,"CheckContainsCardBuff"));
        let create=a.iter().find(|v|has_node(v,"CreateCardBuffBySourceCard"));
        match(check,create){(Some(check),Some(create))=>check["_checkSourceUid"]==true&&check["_sourceType"]=="BUFF_SOURCE"&&create["_sourceType"]=="BUFF_SOURCE"&&create["_lifeType"]=="ALL_THE_TIME"&&create["_useCardBuffKey"]==true&&check["_key"]==create["_cardBuffKey"],_=>false}
    });
    let clear=o.comps.iter().flat_map(|c|c.buffs.get("_passiveBuffs").into_iter().flatten()).filter_map(|b|templates().get(&b.template)).any(|t|{
        let Some(a)=t["eventToActions"]["ON_BUFF_FINISH"].as_array()else{return false;};
        a.len()==1&&has_node(&a[0],"FinishCardBuffByCard")&&a[0]["_exceptOwner"]==false
    });
    marker&&clear
}
pub fn compile(c:&Value,o:&TalentObjs)->Option<Result<Plan,String>>{
    if !c["$equipmentResource"].is_string(){return None;}
    let bb=blackboard(&c["blackboard"]);
    let text=render(c["description"].as_str().unwrap_or(""),&bb).0;
    let prose=c["$equipmentPhaseText"].as_str().unwrap_or(&text);
    let class=|name:&str|o.comps.iter().any(|x|x.class==name);
    let keys=|names:&[&str]|bb.len()==names.len()&&names.iter().all(|k|bb.contains_key(*k));
    let family=if class("GlobalAuraAbility")&&template_node(o,"ON_BEFORE_EP_BREAK_START","FilterEPBreakRecoveryType"){0}
        else if class("PassiveAttachmentAbility")&&keys(&["prob","cold"]){1}
        else if class("PassiveAttachmentAbility")&&keys(&["element_atk_scale"])&&template_node(o,"ON_BUFF_START","IsTargetInEPBreakRecovery"){2}
        else if class("AuraAbility")&&template_node(o,"ON_BUFF_START","CheckCharacterGroupTag")&&keys(&["max_hp"]){3}
        else if class("EmptyAbility")&&keys(&["attack@max_target"]){4}
        else if class("AuraAbility")&&keys(&["hp_ratio","scale"]){5}
        else{return None;};
    Some((||{
        if bb.values().any(|v|!v.is_finite()){return Err("module helper nonfinite operand".into());}
        let get=|k:&str|bb.get(k).copied().ok_or_else(||format!("module helper operand {k} absent"));
        let kind=match family{
            0=>{let(atk,life)=(get("atk")?,get("duration")?);
                if !keys(&["atk","duration"])||atk<=0.0||life<=0.0||!prose.contains(&format!("且在{}秒内攻击力+{}%",n(life),n(atk*100.0))){return Err("burning attack helper complete clause absent".into());}
                // Both selected level-2/3 resources explicitly author 1.
                // Absence, nonintegral values and a changed option cannot
                // silently inherit this target-selection contract.
                let a=o.comps.iter().find(|x|x.class=="GlobalAuraAbility").ok_or("burning attack global aura absent")?;
                let exclude=a.opts.get("_excludeReborningEntity").and_then(|v|v.as_i64().or_else(||v.as_f64().filter(|v|v.is_finite()&&v.fract()==0.0).map(|v|v as i64))).ok_or("GlobalAuraAbility _excludeReborningEntity missing/invalid")?;
                if exclude!=1{return Err("GlobalAuraAbility _excludeReborningEntity unsupported value".into());}
                Kind::BurningAttack{attack:f(atk),life:f(life),exclude_reborning:true}},
            1=>{let(chance,life)=(get("prob")?,get("cold")?);
                attachment_contract(c,o,"prob")?;
                if !(0.0..=1.0).contains(&chance)||life<=0.0||!prose.contains(&format!("攻击有{}%概率造成{}秒",n(chance*100.0),n(life)))||!prose.contains("寒冷"){return Err("cold attachment complete clause absent".into());}
                Kind::HitCold{chance,life:f(life)}},
            2=>{let scale=get("element_atk_scale")?;
                attachment_contract(c,o,"")?;
                if !keys(&["element_atk_scale"])||scale<=0.0||!prose.contains("灼燃损伤")||!prose.contains(&format!("攻击对其额外造成相当于攻击力{}%的元素伤害",n(scale*100.0))){return Err("burning attachment complete clause absent".into());}
                Kind::HitBurnElement{scale:f(scale)}},
            3=>{let value=get("max_hp")?;
                if value<=0.0||!prose.contains(&format!("攻击范围内友军的最大生命值+{}%",n(value*100.0)))||!prose.contains("【莱茵生命】干员的效果翻倍"){return Err("range group HP complete clause absent".into());}
                Kind::RangeHp{value:f(value)}},
            4=>{let count=get("attack@max_target")?;
                if count<1.0||count.fract()!=0.0||!prose.contains(&format!("攻击对{}个目标造成法术伤害",n(count)))||!prose.contains(&format!("治疗{}个友方单位",n(count))){return Err("attack target writer complete clause absent".into());}
                Kind::AttackTargets{count:count as usize}},
            _=>{let(hp,scale)=(get("hp_ratio")?,get("scale")?);
                if !(0.0..=1.0).contains(&hp)||scale<=0.0||!prose.contains(&format!("每个干员低于{}%生命时仅一次立刻获得",n(hp*100.0)))||!prose.contains(&format!("生命上限{}%的",n(scale*100.0)))||!prose.contains("屏障"){return Err("low-health barrier complete clause absent".into());}
                if !barrier_card_scope(o){return Err("low-health barrier card mark lifetime/source cleanup unsupported".into());}
                Kind::LowBarrier{hp:f(hp),scale:f(scale)}}
        };
        Ok(Plan{kind:Host::Native(kind),profession:String::new(),tag:String::new(),members:BTreeSet::new(),skill_index:0,heal_received:Fp::ONE,range_override:None})
    })())
}

pub fn bind(p:&mut Plan,d:&GameData){
    if !matches!(p.kind,Host::Native(Kind::RangeHp{..}|Kind::LowBarrier{..})){return;}
    for(id,c)in d.character_table.as_object().into_iter().flatten(){
        if ["groupId","teamId","nationId"].iter().any(|k|c[*k]=="rhine"){p.members.insert(id.clone());}
    }
}

pub fn validate_aura(p:&crate::talent_aura::Plan)->Result<(),String>{
    if p.kind!=crate::talent_aura::Kind::ShieldSp||!p.text.contains("再部署时间"){return Ok(());}
    let step=p.bb.get("respawn_time").ok_or("shield respawn decrement absent")?.to_f64();
    let cap=p.bb.get("respawn_time_max").ok_or("shield respawn cap absent")?.to_f64();
    if step<=0.0||cap<step||!p.text.contains(&format!("再部署时间-{}s（最多至-{}s）",n(step),n(cap))){return Err("shield respawn complete clause unsupported".into());}
    Ok(())
}

/// comp_of keeps action node kinds and drops nonanimated serialized action
/// payloads. Read that one selected resource's authored payload to retain the
/// deployment-mark target/range contract, including the level-2 asset.
pub fn sea_entry_mark(c:&Value,o:&TalentObjs)->bool{
    if !o.comps.iter().any(|x|x.class=="AppearTalent")||!o.comps.iter().any(|x|x.class=="InstantActionToOwnerAbility"&&x.nodes==["CreateBuffInRange"]){return false;}
    let b=bindings();
    let Some(entries)=c["$equipmentResource"].as_str().and_then(|s|b.get(s))else{return false;};
    entries.iter().filter(|v|v["class"]=="InstantActionToOwnerAbility").any(|v|{
        let Some(raw)=v["fields"]["_actions"]["SerializedState"].as_str()else{return false;};
        let Ok(a)=serde_json::from_str::<Vec<Value>>(raw)else{return false;};
        a.len()==1&&a[0]["_useAttackRange"]==true&&a[0]["_excludeTarget"]==true&&a[0]["_sourceType"]=="SOURCE"&&a[0]["_targetType"]=="TARGET"&&a[0]["_buffs"][0]["buffKey"]=="skadi2_e_003_t_2[sp][mark]"
    })
}
