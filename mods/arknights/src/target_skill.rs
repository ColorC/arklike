//! Shared CastSkill -> animated target Buff host. Source-table operands only.
use crate::{attack_timing::Rec, component::CBuff, opskill::SkillPlan};
use serde::Deserialize;
use serde_json::Value;
use std::{cell::RefCell, collections::{BTreeMap,BTreeSet}, sync::{Arc, OnceLock}};

#[derive(Deserialize)]
struct Entry { components: Vec<Value>, timing: BTreeMap<String, BTreeMap<String, Rec>> }
#[derive(Deserialize)]
struct Assets { entities: BTreeMap<String, Entry>, templates: BTreeMap<String, crate::prefab::TemplateInfo>, marker_reads: BTreeMap<String,Vec<String>> }
fn assets() -> &'static Assets {
    static A: OnceLock<Assets> = OnceLock::new();
    A.get_or_init(|| serde_json::from_str(crate::rule_data_str!("target_skills.json")).expect("target skill source assets"))
}
pub(crate) fn template_info(key: &str) -> Option<&'static crate::prefab::TemplateInfo> { assets().templates.get(key) }

#[derive(Clone, Debug)]
pub struct Plan {
    pub selector: Arc<crate::selector_runtime::SelectorSpec>,
    pub timing: BTreeMap<String, Rec>,
    pub anim: String,
    pub down_anim: String,
    pub up_anim: String,
    pub owner_buffs: usize,
}
impl Plan {
    pub fn timing(&self, dir: crate::snapshot::Direction) -> Result<crate::attack_timing::Timing, String> {
        use crate::snapshot::Direction;
        let key = match dir { Direction::Down if !self.down_anim.is_empty() => &self.down_anim,
            Direction::Up if !self.up_anim.is_empty() => &self.up_anim, _ => &self.anim };
        let rec = self.timing.get(key).ok_or_else(||format!("animated target skill: missing timing {key}"))?;
        // AnimatedActionToTargetAbility is a single-spell class: only the
        // first OnAttack event invokes DoCastOnTargets, even if the clip has more.
        crate::attack_timing::compile(Some(rec), matches!(dir, Direction::Up))
    }
}

fn number(v: &Value, key: &str, expected: &[i64]) -> Result<(), String> {
    if v[key].as_i64().is_some_and(|n|expected.contains(&n)) {Ok(())}
    else {Err(format!("animated target skill {key}={} needs its own Host",v[key]))}
}

pub(crate) fn compile_text(id:&str,lv:&Value)->Option<Result<SkillPlan,String>> {
    let entry=assets().entities.get(id).or_else(||id.split_once('[').and_then(|(base,_)|assets().entities.get(base)))?;
    crate::prefab_target_cast::compile(lv,&entry.components)
}

pub(crate) fn compile(char_id: Option<&str>, id: &str, lv: &Value) -> Option<Result<SkillPlan, String>> {
    let entry = assets().entities.get(id).or_else(||id.split_once('[').and_then(|(base,_)|assets().entities.get(base)))?;
    if entry.components.iter().any(|c|matches!(c["class"].as_str(),Some("AbilitySequenceGroup"|"AbilityParallelGroup"))) {
        return Some(crate::group_skill::compile(char_id,&entry.components,lv));
    }
    Some(bind(char_id, entry, lv))
}

fn bind(char_id: Option<&str>, e: &Entry, lv: &Value) -> Result<SkillPlan, String> {
    let char_id = char_id.ok_or("animated target skill needs an owner asset")?;
    for class in ["CastSkill","AnimatedActionToTargetAbility","SelectorTrigger"] {
        if e.components.iter().filter(|c|c["class"]==class).count()!=1 {return Err(format!("animated target skill requires exactly one {class}"));}
    }
    if e.components.iter().filter(|c|c["class"]=="BuffDuringSkill").count()>1 {return Err("animated target skill multiple BuffDuringSkill components".into());}
    let raw = |class: &str| e.components.iter().find(|c|c["class"]==class).map(|c|&c["fields"]);
    for c in &e.components {
        let class = c["class"].as_str().ok_or("target skill class missing")?;
        if !matches!(class,"CastSkill"|"AnimatedActionToTargetAbility"|"BuffDuringSkill"|"AutoLoadBoxRange"|"BlockedOrAdvancedSelector"|"AdvancedSelector"|"SelectorTrigger")
            && !crate::component::is_presentation(class) {return Err(format!("animated target skill component {class}"));}
    }
    let cast = raw("CastSkill").ok_or("animated target skill CastSkill missing")?;
    let ability = raw("AnimatedActionToTargetAbility").ok_or("animated target ability missing")?;
    if !matches!(lv["skillType"].as_i64(),Some(1|2)) {return Err("animated target skill passive/unknown skill type".into());}
    let sp=&lv["spData"];
    if !matches!(sp["spType"].as_i64(),Some(1|2|4)) {return Err("animated target skill unsupported SP type".into());}
    for key in ["spCost","initSp","increment"] {
        if sp[key].as_f64().is_none_or(|n|!n.is_finite()||n<0.0) {return Err(format!("animated target skill SP field {key} missing/invalid"));}
    }
    if sp["maxChargeTime"].as_u64().is_none_or(|n|n==0||n>u32::MAX as u64) {return Err("animated target skill charge count missing/invalid".into());}
    for entry in lv["blackboard"].as_array().ok_or("animated target skill blackboard missing")? {
        if entry["key"].as_str().is_none_or(|k|k.is_empty())||entry["value"].as_f64().is_none_or(|v|!v.is_finite()) {
            return Err("animated target skill blackboard key/value missing/invalid".into());
        }
        if entry["valueStr"].as_str().is_some_and(|s|!s.is_empty()) {return Err("animated target skill string blackboard Host pending".into());}
    }
    let cast_fields=["m_Enabled","_maxTriggerTime","_allowSpRecoveryWhenAffecting","_limitGlobalTriggerTime","_hidden","_showSpBarEvenHidden","_showSpAsBulletMode","_showSpRatioAsProgress","_playCharWordVoice","_playCharWordWithPassiveType","_earlyVoice","_canCastWithNoSp","_canSilenced","_canUseInAbnormalState","_defaultModeIndex","_attackBlackboardModeIndex","_extraAttackBlackboardModeIndices","_rangeIdModeIndex","_extraRangeIdModeIndices","_rangeIdUsageType","_writeDurationToAttackBlackboard","_attachSignalIds","_extraAbilities","_useEscapeTime","_earlySkillFinishAtAttackFinished","_stopAffectOnInterrupt","_showProgressToNext","_hideSkillStackCount","_hideHudSkillStackCount","_playSkillBeginAnim","_beginAnim","_beginAnimDown","_beginEffect","_useFaceVector","_beginAnimValidator","_availableValidator","_trigger","_switchToState","_uninterruptibleOnAbilityPredelay","_canSwitchDuringBorn","_canCastDuringBorn","_checkHasTargetBeforeDoCast","_useTriggerInManualMode","_allowNoTarget","_shouldCastLikeAttack","_isRemoteControlled","_hideRangeToShow","_forceToShowRange","_forceUseBaseShowRange","_rangeToShow","_recoverSpIfNoTarget","_resetAbilityCooldownWhenCastEnd","_onlyAvailableWhenTokenValid","_hasUniStackColor","_skipSpCheckInSkillState"];
    let ability_fields=["m_Enabled","_selector","_metadata","_interruptAbilityOnDetach","_attachPassiveBuffsOnDummy","_ignoreIfOwnerDead","_forceAsDmgOrHealAbility","_waitForAttackEvent","_interuptIfTargetDead","_resetCdStrategy","_selectTargetSource","_selectTargetTiming","_timeMode","_alwaysIncludeTarget","_allowNoTarget","_animKey","_endAnimKey","_downAnimKey","_downEndAnimKey","_upAnimKey","_upEndAnimKey","_cooldown","_cooldownKey","_preDelay","_escapeTime","_faceToTarget","_faceToDefault","_faceToFront","_faceToFirstCastTarget","_checkFaceToFirstCastTargetDownAttack","_forceFaceToDirection","_activeBuffs","_maxAnimScale","_onlyPlayEndAnimWhenIsLastAbility","_ignorePalsyInterrupt","_affectedBySlowDown","_actions","_attackType","_useDynamicAttackType"];
    for (value,fields) in [(cast,cast_fields.as_slice()),(ability,ability_fields.as_slice())] {
        if let Some(k)=value.as_object().ok_or("target skill fields missing")?.keys().find(|k|!fields.contains(&k.as_str())) {return Err(format!("animated target skill unknown field {k}"));}
        number(value,"m_Enabled",&[1])?;
    }
    if lv["duration"].as_f64()!=Some(0.0) || lv["durationType"].as_i64()!=Some(0) {return Err("animated target skill duration contract".into());}
    // CastSkill.DoCast: target check precedes ReduceSp. This adapter
    // hosts the selector-triggered, state-switching cast, not extra abilities.
    for k in ["_useEscapeTime","_earlySkillFinishAtAttackFinished","_stopAffectOnInterrupt","_playSkillBeginAnim","_useFaceVector","_recoverSpIfNoTarget","_shouldCastLikeAttack","_isRemoteControlled","_onlyAvailableWhenTokenValid","_skipSpCheckInSkillState","_canCastWithNoSp","_canSilenced","_canUseInAbnormalState","_writeDurationToAttackBlackboard","_attachSignalIds","_uninterruptibleOnAbilityPredelay","_limitGlobalTriggerTime"] {number(cast,k,&[0])?;}
    for k in ["_switchToState","_checkHasTargetBeforeDoCast","_useTriggerInManualMode","_resetAbilityCooldownWhenCastEnd"] {number(cast,k,&[1])?;}
    number(cast,"_allowNoTarget",&[0])?;
    for k in ["_canSwitchDuringBorn","_canCastDuringBorn"] {number(cast,k,&[1])?;}
    number(cast,"_rangeIdUsageType",&[7])?;
    number(cast,"_allowSpRecoveryWhenAffecting",&[0,1])?;
    number(cast,"_maxTriggerTime",&[-1])?;
    number(cast,"_defaultModeIndex",&[-1,0])?;
    for k in ["_attackBlackboardModeIndex","_rangeIdModeIndex"] {number(cast,k,&[-1,0])?;}
    for k in ["_extraAbilities","_extraAttackBlackboardModeIndices","_extraRangeIdModeIndices"] {
        if !cast[k].as_array().is_some_and(|a|a.is_empty()) {return Err(format!("animated target skill {k}"));}
    }
    for k in ["_beginAnimValidator","_availableValidator"] {if !cast[k].is_null(){return Err(format!("animated target skill {k}"));}}
    // No custom action body is silently replaced by damage.
    if ability["_actions"]["SerializedState"].as_str()!=Some("null") {return Err("animated target skill action body".into());}
    for k in ["_selectTargetSource","_selectTargetTiming","_allowNoTarget","_waitForAttackEvent","_interruptAbilityOnDetach"] {number(ability,k,&[1])?;}
    number(ability,"_timeMode",&[0])?;
    for k in ["_faceToDefault","_attachPassiveBuffsOnDummy","_resetCdStrategy","_attackType"] {number(ability,k,&[1])?;}
    for k in ["_onlyPlayEndAnimWhenIsLastAbility","_ignorePalsyInterrupt"] {number(ability,k,&[0])?;}
    for k in ["_alwaysIncludeTarget","_interuptIfTargetDead","_ignoreIfOwnerDead","_forceAsDmgOrHealAbility","_useDynamicAttackType","_affectedBySlowDown","_forceFaceToDirection","_faceToTarget","_faceToFront","_faceToFirstCastTarget","_checkFaceToFirstCastTargetDownAttack"] {number(ability,k,&[0])?;}
    for k in ["_cooldown","_preDelay","_escapeTime"] {if ability[k].as_f64()!=Some(0.0){return Err(format!("animated target skill {k}"));}}
    for k in ["_endAnimKey","_downEndAnimKey","_upEndAnimKey"] {if ability[k].as_str()!=Some(""){return Err(format!("animated target skill {k}"));}}
    let selector_ref=ability["_selector"]["$ref"].as_str().ok_or("animated target skill selector reference")?;
    let trigger_ref=cast["_trigger"]["$ref"].as_str().ok_or("animated target skill trigger reference")?;
    if selector_ref.split_once('#').map(|x|x.0)!=trigger_ref.split_once('#').map(|x|x.0) {return Err("target skill independent trigger selector".into());}
    let trigger=raw("SelectorTrigger").ok_or("animated target skill SelectorTrigger missing")?;
    number(trigger,"_keepTarget",&[0])?; number(trigger,"_minTargetNum",&[1])?; number(trigger,"_overrideSearchTargetTick",&[-1])?;
    let raw_entity=serde_json::json!({"components":e.components});
    let p=crate::predefined_assets::prefab(&raw_entity);
    let a=p.comps.iter().find(|c|c.class=="AnimatedActionToTargetAbility").ok_or("target ability conversion")?;
    let bb=crate::skill::blackboard(&lv["blackboard"]);
    let reads=RefCell::new(BTreeSet::new());
    let get=|key:&str| {
        let key=key.to_ascii_lowercase();let value=bb.get(&key).copied();
        if value.is_some(){reads.borrow_mut().insert(key);}
        value
    };
    let selector=crate::selector_runtime::compile_selector(&p,a,&get)?;
    let owner_buffs=raw("BuffDuringSkill").map(|b|&b["_buffs"]);
    if let Some(b)=raw("BuffDuringSkill") {
        number(b,"m_Enabled",&[1])?;
        if b.as_object().ok_or("BuffDuringSkill fields")?.keys().any(|k|!matches!(k.as_str(),"m_Enabled"|"_buffs")) {return Err("BuffDuringSkill additional fields".into());}
    }
    let bind_buffs=|values:&Value, enemy:bool|->Result<Vec<CBuff>,String>{
        let values=values.as_array().ok_or("target skill buff list missing")?;
        let mut result=Vec::new();
        for value in values {
            let b=crate::prefab::buff_of(value);
            if let Some(mut bound)=crate::component::bind_buff(&b,&get,enemy,true)? {
                if !b.strip_bb {crate::opskill::retain_level_blackboard(&mut bound,&bb);}
                result.push(bound);
            }
        }
        Ok(result)
    };
    let skill_start=match owner_buffs {Some(v)=>bind_buffs(v,false)?,None=>Vec::new()};
    let buffs=bind_buffs(&ability["_activeBuffs"],true)?;
    // Sibling marker reads are real source dependencies, not evidence that
    // every transported blackboard key has an implemented effect consumer.
    for buff in &skill_start {
        for key in assets().marker_reads.get(&buff.key).into_iter().flatten() {
            if bb.contains_key(key) {reads.borrow_mut().insert(key.clone());}
        }
    }
    if let Some(key)=bb.keys().find(|k|!reads.borrow().contains(*k)) {return Err(format!("animated target skill blackboard {key} has no source consumer"));}
    if buffs.is_empty(){return Err("animated target skill has no target buffs".into());}
    let plan=Plan {selector:Arc::new(selector),timing:e.timing.get(char_id).cloned().ok_or("animated target skill owner timing missing")?,
        anim:ability["_animKey"].as_str().ok_or("target skill anim key")?.into(),
        down_anim:ability["_downAnimKey"].as_str().ok_or("target skill down anim key")?.into(),
        up_anim:ability["_upAnimKey"].as_str().ok_or("target skill up anim key")?.into(),owner_buffs:skill_start.len()};
    for dir in [crate::snapshot::Direction::Up,crate::snapshot::Direction::Down,crate::snapshot::Direction::Left,crate::snapshot::Direction::Right] {plan.timing(dir)?;}
    // [STUB CastSkill/AnimatedActionToTargetAbility] A-9806: source animation
    // hit/end times bound to the existing fixed-tick skill state. Buff graphs,
    // source-table count/scale and BuffDuringSkill markers own the effects.
    Ok(SkillPlan {buffs,skill_start,target_cast:Some(Arc::new(plan)),infinite:true,switch_state:true,
        recover_sp_when_affecting:Some(cast["_allowSpRecoveryWhenAffecting"]==1),..Default::default()})
}
