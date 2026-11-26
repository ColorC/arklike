//! Authored non-overload BurstCastSkill -> BurstAttackGroup normal child.
//! The three source instances are retained. Overload and closing casts are
//! separate contracts; this module does not claim their complete lifecycle.
use crate::{data::{DamageType,OperatorTemplate},fp::Fp};
use serde_json::Value;
use std::{collections::{BTreeMap,BTreeSet},sync::{Arc,OnceLock}};

struct Input{raw:Value,normal_timing:OnceLock<Result<crate::attack_timing::Rec,String>>}
struct Inputs{groups:BTreeMap<String,Input>,skills:BTreeMap<String,Value>}
fn inputs()->&'static Inputs{
    static DATA:OnceLock<Inputs>=OnceLock::new();
    DATA.get_or_init(||{
        let raw:Value=serde_json::from_str(crate::rule_data_str!("burst_attack_inputs.json")).expect("original BurstAttack inputs");
        let groups=raw["groups"].as_object().unwrap().iter().map(|(k,v)|(k.clone(),Input{raw:v.clone(),normal_timing:OnceLock::new()})).collect();
        let skills=raw["skills"].as_object().unwrap().iter().map(|(k,v)|(k.clone(),v.clone())).collect();
        Inputs{groups,skills}
    })
}
fn integer(v:&Value,k:&str)->Result<i64,String>{v[k].as_i64().ok_or_else(||format!("Burst original integer {k} missing"))}
fn boolean(v:&Value,k:&str)->Result<bool,String>{match integer(v,k)?{0=>Ok(false),1=>Ok(true),_=>Err(format!("Burst original bool {k} invalid"))}}
fn number(v:&Value,k:&str)->Result<f64,String>{v[k].as_f64().filter(|v|v.is_finite()).ok_or_else(||format!("Burst original numeric {k} missing/invalid"))}
fn text<'a>(v:&'a Value,k:&str)->Result<&'a str,String>{v[k].as_str().ok_or_else(||format!("Burst original string {k} missing"))}
fn reference(v:&Value)->Result<(&str,&str),String>{v["$ref"].as_str().and_then(|s|s.rsplit_once('#')).ok_or("Burst original component reference missing".into())}
fn fields<'a>(input:&'a Input,path:&str,class:&str)->Result<&'a Value,String>{
    let mut found=input.raw["components"].as_array().ok_or("Burst components missing")?.iter().filter(|c|c["go_path"]==path&&c["class"]==class);
    let row=found.next().ok_or_else(||format!("Burst component {path}#{class} missing"))?;
    if found.next().is_some(){return Err(format!("Burst component {path}#{class} ambiguous"));}
    Ok(&row["fields"])
}
fn normal_source(input:&Input)->Result<(&str,&Value),String>{
    let root=text(&input.raw,"root")?;let group=fields(input,root,"BurstAttackGroup")?;
    let configs=group["_abilityConfigs"].as_array().filter(|v|v.len()==1).ok_or("Burst normal config count Host pending")?;
    let (path,class)=reference(&configs[0]["_ability"])?;
    if class!="RangedAttack"{return Err(format!("Burst normal child {class} Host pending"));}
    Ok((path,fields(input,path,class)?))
}
fn timing(input:&'static Input)->Result<&'static crate::attack_timing::Rec,String>{
    input.normal_timing.get_or_init(||{
        let (_,a)=normal_source(input)?;let anim=text(a,"_animKey")?;
        let clips=&input.raw["animations"];
        let aliases=clips["animator"]["animations"].as_array().ok_or("Burst animator aliases missing")?;
        let alias=aliases.iter().find(|r|r["animKey"]==anim).ok_or("Burst animation key missing")?;
        let name=text(alias,"animName")?;let speed=number(alias,"speed")?;
        if speed<=0.{return Err("Burst animation speed Host pending".into());}
        let read=|set:&str|->Result<(f64,Vec<f64>),String>{
            let skeleton=&clips["sets"][set];
            if skeleton["status"]!="ok"{return Err(format!("Burst {set} Spine source unavailable"));}
            let row=&skeleton["animations"][name];let duration=number(row,"duration")?/speed;
            let events=row["events"].as_array().ok_or("Burst animation events missing")?.iter().filter(|e|e["name"]=="OnAttack")
                .map(|e|number(e,"t").map(|t|t/speed)).collect::<Result<Vec<_>,_>>()?;
            Ok((duration,events))
        };
        let (front,events)=read("front")?;let (back,back_events)=read("back")?;
        let raw=serde_json::json!({"class":"RangedAttack","anim_key":anim,"wait_event":boolean(a,"_waitForAttackEvent")?,
            "pre_delay":number(a,"_preDelay")?,"escape_time":number(a,"_escapeTime")?,"max_anim_scale":number(a,"_maxAnimScale")?,
            "time_mode":integer(a,"_timeMode")?,"select_timing":integer(a,"_selectTargetTiming")?,"clip":front,"event":events.first(),
            "refused":null,"back":if front!=back||events!=back_events{serde_json::json!({"clip":back,"event":back_events.first()})}else{Value::Null}});
        serde_json::from_value(raw).map_err(|e|format!("Burst timing input {e}"))
    }).as_ref().map_err(Clone::clone)
}

#[derive(Clone,Debug)]
pub(crate) struct Plan{
    pub group:String,pub mode:u8,pub mode_name:String,pub normal_path:String,
    pub spell_buffs:Vec<crate::component::CBuff>,pub facing:crate::attack_timing::FacingOptions,
}
impl Plan{
    pub(crate) fn profile(&self)->Result<crate::replacement::Profile,String>{
        let input=inputs().groups.get(&self.group).ok_or("Burst group identity missing")?;
        let (_,a)=normal_source(input)?;let key=text(a,"_projectileKey")?;
        let p=crate::prefab::get().projectiles.get(key).ok_or_else(||format!("Burst projectile {key} missing"))?;
        if p.hit.is_some()||p.lasso.is_some(){return Err("Burst custom projectile hit Host pending".into());}
        let speed=p.speed.filter(|v|v.is_finite()&&*v>0.).ok_or("Burst projectile speed missing")?;
        let dtype=match integer(a,"_damageType")?{1=>DamageType::Physical,2=>DamageType::Magical,3=>DamageType::True,_=>return Err("Burst damage type Host pending".into())};
        Ok(crate::replacement::Profile{rec:timing(input)?,dtype,
            projectile:Some(Arc::new(crate::nodes::ProjSpec{key:key.into(),speed:Fp::from_data(speed),area:None,actions:Vec::new(),reached_actions:Vec::new(),hits:None})),
            reset_cd_strategy:u8::try_from(integer(a,"_resetCdStrategy")?).map_err(|_|"Burst reset strategy invalid")?,
            recover_target_dead:false,multi:false,ranged_repeat:None,
            targets:crate::replacement::TargetSpec{source:integer(a,"_selectTargetSource")?,selector:None,always_include:boolean(a,"_alwaysIncludeTarget")?,allow_no_target:boolean(a,"_allowNoTarget")?},cancel_empty:false})
    }
}

/// Original non-overload branch only. The overload callers are enumerated in
/// the same source leaf and retain their separately audited Host boundary.
pub(crate) fn bind(template:&mut OperatorTemplate,level:&Value)->Result<(),String>{
    let Some(def)=template.skill.as_ref()else{return Ok(());};
    let Some(key)=def.prefab_id.as_deref()else{return Ok(());};
    let Some(raw)=inputs().skills.get(key)else{return Ok(());};
    let cast=raw.as_array().ok_or("Burst skill components missing")?.iter().find(|c|c["class"]=="BurstCastSkill").ok_or("BurstCastSkill source missing")?;
    let c=&cast["fields"];
    if boolean(c,"_isOverloadSkill")?{return Ok(());}
    for flag in ["_fromMainRawAttack","_useExtraModeProgress","_checkBulletProgressValid","_burstOnOverload"]{
        if boolean(c,flag)?{return Err(format!("BurstCastSkill {flag} Host pending"));}
    }
    if !boolean(c,"_fetchFromMainAttack")?||!boolean(c,"_finishSkillWithProgress")?||!boolean(c,"_canDiscardRemainingCount")?
        ||!c["_extraModeIndex"].as_array().is_some_and(|v|v.is_empty()){return Err("BurstCastSkill progress source Host pending".into());}
    let mode=u8::try_from(integer(c,"_modeIndex")?).map_err(|_|"Burst mode index invalid")?;
    let mut groups=inputs().groups.iter().filter(|(_,g)|g.raw["owner"]==template.char_id&&g.raw["mode_index"]==mode);
    let (group,input)=groups.next().ok_or("Burst actual mode group missing")?;
    if groups.next().is_some(){return Err("Burst actual mode group ambiguous".into());}
    let root=text(&input.raw,"root")?;let g=fields(input,root,"BurstAttackGroup")?;
    let mode_fields=&input.raw["mode"]["fields"];
    if !mode_fields["_combat"].is_null()||reference(&mode_fields["_attack"])?!=(root,"BurstAttackGroup"){
        return Err("Burst actual mode slot references differ".into());
    }
    for name in ["_updateCooldownBySubAbilityCooldownDuringCasting","_updateSubAbilitiesWhenExtendUpdated","_updateCooldownAfterSubAbilitiesAttached",
        "_selectAbilitySequentially","_useSubAbilityEscapeTime","_firstAttackIfAbilityChanged","_resetSubAbilities","_resetSubAbilityCooldown",
        "_useCurAbCheckAtPreCastPhase","_checkIAlwaysTriggerBySubAbility","_finishByCbOnlyFromSubAbility"]{
        if boolean(g,name)?{return Err(format!("BurstAttackGroup {name} Host pending"));}
    }
    if integer(g,"_coolDownAbilityIndex")?!=0||integer(g,"_timeMode")?!=0||!boolean(g,"_clearInternalCooldownWhenFinish")?{
        return Err("BurstAttackGroup cooldown contract Host pending".into());
    }
    let config=&g["_abilityConfigs"][0];
    for name in ["_alwaysUseTrigger","_useInputTarget","_checkInputTargetInTrigger"]{if boolean(config,name)?{return Err(format!("Burst normal config {name} Host pending"));}}
    let (normal_path,a)=normal_source(input)?;
    for name in ["_interuptIfTargetDead","_useDynamicAttackType","_waitForProjectileInvalid","_fireAttackFinishWhenProjectileInvalid",
        "_emitToInputPosWhenTargetIsInvalid","_emitToInputRootTileWhenTargetIsInvalid","_useMountGroup","_useCachedAtkOnly","_transferSource","_fireCreateProjectileEvent"]{
        if boolean(a,name)?{return Err(format!("Burst RangedAttack {name} Host pending"));}
    }
    if !a["_selector"].is_null()||integer(a,"_selectTargetSource")?!=2||!boolean(a,"_alwaysIncludeTarget")?||boolean(a,"_allowNoTarget")?
        ||integer(a,"_timeMode")?!=0||integer(a,"_projectileDestination")?!=0
        ||!a["_activeBuffs"].as_array().is_some_and(|v|v.is_empty())||!a["_extraProjectileKeys"].as_array().is_some_and(|v|v.is_empty()){
        return Err("Burst normal child target/delivery contract Host pending".into());
    }
    for key in ["_downAnimKey","_upAnimKey","_downEndAnimKey","_upEndAnimKey"]{if text(a,key)?!=""{return Err(format!("Burst directional {key} Host pending"));}}
    if integer(a,"_elementDamageType")?!=0||number(a,"_epDamageRatio")?!=0.||integer(a,"_extraDamageType")?!=0{
        return Err("Burst elemental/extra damage Host pending".into());
    }
    let counter=fields(input,root,"AbilityEventCounter")?;
    for name in ["_useAnotherBBKey","_resetImmediatelyWhenProgressEnd","_resetWhenAttackFinished","_overrideRecoverCountLimit",
        "_forceAbilityWaitForPeriodWhenFinalCastEnd","_persistRemainingCountToSharedBlackboard"]{
        if boolean(counter,name)?{return Err(format!("Burst AbilityEventCounter {name} Host pending"));}
    }
    if integer(counter,"_countEvent")?!=4||!boolean(counter,"_resetAfterEnd")?||!boolean(counter,"_ignoreTriggerOnce")?{
        return Err("Burst AbilityEventCounter event contract Host pending".into());
    }
    let bb=crate::skill::blackboard(&level["blackboard"]);
    if bb.get("attack@max_target").is_some_and(|v|*v!=1.){return Err("Burst normal trigger target count Host pending".into());}
    let capacity=bb.get("attack@trigger_time").copied().unwrap_or(integer(counter,"_triggerTimeCount")? as f64);
    if capacity<=0.||capacity.fract()!=0.||capacity>u32::MAX as f64{return Err("Burst nonintegral/native-overflow count Host pending".into());}
    let per_attack=u32::try_from(integer(counter,"_expendPerTrigger")?).map_err(|_|"Burst count expenditure invalid")?;
    let atk_key=text(a,"_atkScaleKey")?;
    let scale=Fp::from_data(number(a,"_atkScale")?).mul(Fp::from_data(bb.get(&format!("attack@{atk_key}")).copied().unwrap_or(1.)));
    let mut spell_buffs=Vec::new();
    let order=input.raw["component_order"][normal_path]["logic"].as_array().ok_or("Burst native component order missing")?;
    let linked=order.iter().position(|v|v[1]=="BehaviourLink").ok_or("Burst actual linked counter component missing")?;
    if order.iter().enumerate().any(|(i,v)|v[1]=="BuffToOwner"&&i>=linked){return Err("Burst after-count BuffToOwner order Host pending".into());}
    let get=|k:&str|bb.get(&format!("attack@{}",k.to_ascii_lowercase())).copied();
    for raw in input.raw["components"].as_array().unwrap().iter().filter(|c|c["go_path"]==normal_path){
        let fields=&raw["fields"];
        match raw["class"].as_str().ok_or("Burst child class unidentified")?{
            "RangedAttack"=>{},
            "BuffToOwner"=>{
                if integer(fields,"_runActionOnEvent")?!=4||integer(fields,"_extraCondition")?!=0||boolean(fields,"_onlyRunOnce")?{
                    return Err("Burst normal BuffToOwner event Host pending".into());
                }
                for b in fields["_buffs"].as_array().ok_or("Burst BuffToOwner BuffData[] missing")?{
                    if let Some(buff)=crate::component::bind_buff(&crate::prefab::buff_of(b),&get,false,true)?{spell_buffs.push(buff);}
                }
            },
            "BehaviourLink"=>{let(p,k)=reference(&fields["_linkedBehaviour"])?;if p!=root||k!="AbilityEventCounter"{return Err("Burst linked counter source Host pending".into());}},
            "UberEffectEmitter"=>{if boolean(fields,"_convertCastEndToAttachFinish")?||boolean(fields,"_recalculatePlaybackSpeed")?||number(fields,"_preDelayFactor")?!=0.{return Err("Burst emitter timing Host pending".into());}},
            name=>return Err(format!("Burst normal child component {name} Host pending")),
        }
    }
    let selector_path=reference(&config["_trigger"] )?.0;
    let selector=fields(input,selector_path,"SecondaryFilterAdvancedSelector")?;
    if integer(selector,"_secondaryFilter")?!=0||integer(selector,"_postFilter")?!=4||integer(selector,"_maxNum")?!=1||integer(selector,"_limitTargetNum")?!=1{
        return Err("Burst normal selector contract Host pending".into());
    }
    let base=input.raw["default_controls"].as_array().ok_or("Burst base selector comparison input missing")?.iter()
        .find(|c|c["class"]=="AdvancedSelector").ok_or("Burst compatible inherited selector input missing")?;
    for (key,value) in base["fields"].as_object().ok_or("Burst inherited selector fields missing")?{
        if selector.get(key)!=Some(value){return Err(format!("Burst inherited selector {key} differs: concrete query Host pending"));}
    }
    for key in ["_filterTag","_buffKey","_excludeEnemyInRootTileAtFirst"]{if text(selector,key)?!=""{return Err(format!("Burst secondary selector {key} Host pending"));}}
    for key in ["_withoutThisBuff","_filterBuffSource"]{if boolean(selector,key)?{return Err(format!("Burst secondary selector {key} Host pending"));}}
    if !selector["_buffKeyPairs"].as_array().is_some_and(|v|v.is_empty()){return Err("Burst secondary buff pairs Host pending".into());}
    let mode_name=text(&input.raw["mode"],"go_path")?.rsplit('/').next().ok_or("Burst mode name missing")?.to_string();
    let facing=crate::attack_timing::FacingOptions{target:boolean(a,"_faceToTarget")?,default:boolean(a,"_faceToDefault")?,front:boolean(a,"_faceToFront")?,
        first_target:boolean(a,"_faceToFirstCastTarget")?,check_first_down:boolean(a,"_checkFaceToFirstCastTargetDownAttack")?,force:boolean(a,"_forceFaceToDirection")?};
    let plan=Plan{group:group.clone(),mode,mode_name:mode_name.clone(),normal_path:normal_path.into(),spell_buffs,facing};
    plan.profile()?;
    let native_ammo=crate::ammo::Plan{kind:crate::ammo::Kind::CloseVolley,values:bb.iter().map(|(k,v)|(k.clone(),Fp::from_data(*v))).collect(),
        charged_capacity:None,capacity:capacity as u32,per_attack,attack:crate::buff::AttackMod{scale,times:1,max_target:1,dtype:None},mods:Vec::new(),camouflage:false,
        cost_per_attack:0,penetrate_fixed:Fp::ZERO,immediate_heal:None,max_triggers:None,ranged_weapon_first:false,trigger_first_talent:false,first_talent_stun:None,
        stun_scale:None,frozen_scale:None,cold_on_hit:None,abnormal_heal:false,heal_scale:None,trait_heal:None,close_random:true,flying_first:true,
        laterano:BTreeSet::new(),wanted_interval:Fp::ZERO,wanted_damage_scale:Fp::ZERO,token:None};
    // Actual fields replace the old prose-derived normal-ammo plan. The
    // closing command must be routed to its source-specific Host separately.
    let definition=template.skill.as_mut().unwrap();
    let compiled=Arc::make_mut(definition.prefab.as_mut().ok_or("Burst skill plan missing")?);
    compiled.mode=Some((mode,mode_name.clone()));compiled.attack=Some(native_ammo.attack);compiled.ammo=Some(Arc::new(native_ammo));
    compiled.native_burst=Some(Arc::new(plan));
    template.skill_switch=Some((mode,mode_name));
    template.has_combat.1=false;
    template.attack_motion.1=Some(integer(selector,"_targetMotion")?);
    Ok(())
}
