//! Authored BasicSkill scalars and ReplacementSkill attack host.
//! Assets rule-spec, source contracts current81: 11b90/11c87, 11daf/11db0/11db1.
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use crate::data::DamageType;
use crate::fp::Fp;

#[derive(Deserialize)]
struct Defaults { index: i64, custom_provider: Vec<String> }
#[derive(Deserialize)]
struct Data { defaults: BTreeMap<String, Defaults>, replacement: BTreeMap<String, Replacement>, unsupported_replacement: BTreeMap<String,String> }
#[derive(Deserialize)]
pub(crate) struct Replacement {
    pub class: String,
    pub options: Value,
    pub attack_class: String,
    pub attack: Value,
    pub other_classes: Vec<String>,
    pub timing: BTreeMap<String, crate::attack_timing::Rec>,
    #[serde(default)]
    pub selector_comps: Vec<crate::prefab::Comp>,
}
fn data() -> &'static Data {
    static D: OnceLock<Data> = OnceLock::new();
    D.get_or_init(|| serde_json::from_str(crate::rule_data_str!("replacement_skills.json")).expect("replacement_skills.json"))
}
#[derive(Deserialize)]
struct Effects { templates: BTreeMap<String,crate::prefab::TemplateInfo>, ranges: BTreeMap<String,Vec<(i32,i32)>> }
fn effects() -> &'static Effects {
    static E: OnceLock<Effects> = OnceLock::new();
    E.get_or_init(||serde_json::from_str(crate::rule_data_str!("replacement_effects.json")).expect("replacement effect sources"))
}
pub(crate) fn template_info(key:&str)->Option<&'static crate::prefab::TemplateInfo>{effects().templates.get(key)}
pub(crate) fn fixed_grid(id:&str)->Option<&'static Vec<(i32,i32)>>{effects().ranges.get(id)}
pub(crate) fn scale_key(id: &str) -> Option<&'static str> {
    lookup(&data().replacement, id)?.attack["_atkScaleKey"].as_str()
}
/// Authored projectile identity and geometry for the literal compound host.
pub(crate) fn literal_projectile(id: &str) -> Option<Option<(String,f64,Option<f64>)>> {
    let r=lookup(&data().replacement,id)?;
    if !matches!(r.attack_class.as_str(),"RangedAttack"|"MultiRangedAttack"){return Some(None);}
    let key=r.attack["_projectileKey"].as_str()?;
    let p=crate::prefab::get().projectiles.get(key)?;
    Some(Some((key.into(),p.speed.filter(|v|v.is_finite()&&*v>0.0)?,p.radius)))
}
fn lookup<'a,T>(map: &'a BTreeMap<String,T>, id: &str) -> Option<&'a T> {
    map.get(id).or_else(|| id.split_once('[').and_then(|(base,_)| map.get(base)))
}
/// BasicSkill.GetDefaultModeIndex: native base provider returns -1; only
/// MoveLikeRespawnByProjectileBehaviour overrides it in current81 metadata.
pub(crate) fn default_index(id: &str) -> Result<i64,String> {
    let Some(d)=lookup(&data().defaults,id) else {
        // Predefined skills have their own extracted prefab closure. Read the
        // actual root BasicSkill scalar; child PassiveSkills do not override it.
        let raw=crate::predefined_assets::doc()["skills"].get(id)
            .ok_or_else(||format!("{id}: BasicSkill default mode asset not extracted"))?;
        return extracted_default_index(raw);
    };
    if !d.custom_provider.is_empty() { return Err(format!("{id}: custom default-mode provider {:?} needs its host",d.custom_provider)); }
    Ok(d.index)
}
fn extracted_default_index(raw: &Value) -> Result<i64,String> {
    let components=raw["components"].as_array().ok_or("BasicSkill components missing")?;
    let root=components.iter().find(|c|c["kind"]=="skill").ok_or("BasicSkill root missing")?;
    if !matches!(root["class"].as_str(),Some("BasicSkill"|"PassiveSkill"|"CastSkill")) {
        return Err(format!("{}: default-mode provider needs its host",root["class"]));
    }
    if components.iter().any(|c|c["class"]=="MoveLikeRespawnByProjectileBehaviour") {
        return Err("custom default-mode provider needs its host".into());
    }
    root["fields"]["_defaultModeIndex"].as_i64().ok_or("BasicSkill _defaultModeIndex missing".into())
}
fn on_tick_allowed(options: &Value) -> bool {
    options.get("_allowReplacementOnTick").is_some_and(|v| v.as_bool().unwrap_or(false) || v.as_i64().is_some_and(|n| n != 0))
}
#[cfg(all(test, feature = "repo-tests"))]
#[test]
fn replacement_skill_fixed_assets_run_tick_mode_1() {
    // etlchi / highmo and every other ReplacementSkillFixed asset: mode 1.
    let fixed: Vec<_> = data().replacement.iter().filter(|(_, r)| r.class == "ReplacementSkillFixed").collect();
    assert!(fixed.iter().any(|(k, _)| k.as_str() == "skchr_etlchi_1") && fixed.iter().any(|(k, _)| k.as_str() == "skchr_highmo_1"));
    assert!(fixed.iter().all(|(_, r)| !on_tick_allowed(&r.options)));
    assert!(on_tick_allowed(&serde_json::json!({"_allowReplacementOnTick": 1})));
}
#[cfg(all(test, feature = "repo-tests"))]
#[test]
fn stationary_replacement_projectile_flies_at_speed_zero() {
    // projectile_svrash_s1: SimpleProjectile without a movement, life 0.22 s,
    // hits its trace target at the end (data/projectile_lifetimes.json).
    let bb = |k: &str| (k == "atk_scale").then_some(2.9);
    let p = profile("skchr_svrash_1", "char_172_svrash", 1, 1, &bb).expect("svrash S1 profile");
    let proj = p.projectile.expect("ranged replacement");
    assert_eq!(proj.key, "projectile_svrash_s1");
    assert_eq!(proj.speed, crate::fp::Fp::ZERO);
    assert!(crate::projectile_motion::stationary_life("projectile_svrash_s1").is_some());
}
fn int(v: &Value,k:&str) -> Result<i64,String> {v[k].as_i64().ok_or_else(||format!("replacement field {k} not extracted"))}
fn flag(v:&Value,k:&str) -> Result<bool,String> {v[k].as_bool().or_else(||v[k].as_i64().map(|n|n!=0)).ok_or_else(||format!("replacement flag {k} not extracted"))}

#[derive(Clone, Debug)]
pub(crate) struct TargetSpec {
    pub source: i64,
    pub selector: Option<Arc<crate::selector_runtime::SelectorSpec>>,
    pub always_include: bool,
    pub allow_no_target: bool,
}

pub(crate) struct Profile {
    pub reset_cd_strategy: u8,
    pub rec: &'static crate::attack_timing::Rec,
    pub dtype: DamageType,
    pub projectile: Option<Arc<crate::nodes::ProjSpec>>,
    pub recover_target_dead: bool,
    pub multi: bool,
    /// MultiRangedAttack fixed-seconds wait: additional spells and animation-scale delta.
    pub ranged_repeat: Option<(u32, Fp)>,
    pub targets: TargetSpec,
    pub cancel_empty: bool,
}

pub(crate) fn profile(id:&str,char_id:&str,times:u32,_max_target:u32, bb:&dyn Fn(&str)->Option<f64>) -> Result<Profile,String> {
    let r=lookup(&data().replacement,id).ok_or_else(||format!("{id}: {}", lookup(&data().unsupported_replacement,id).map(String::as_str).unwrap_or("ReplacementSkill attack asset not extracted")))?;
    if r.class != "ReplacementSkill" && r.class != "ReplacementSkillFixed" {return Err("replacement skill class host".into());}
    // ReplacementSkillFixed.get_replacementOnTickMode = `_allowReplacementOnTick` ? 2: 1
    // (an unserialized field stays false: ctor does not set it). Mode 1:
    // ReplacementSkill.CanAutoCastOnTick returns false and m_isPreRegistered is only
    // set by the mode-2 branch of OnAutoCastTriggeredOnTick, so OnBeforeAttack
    // is NextAttackOrCombatSkill.OnBeforeAttack, as for mode 0 without a `_trigger` (the tick cast
    // in NextAttackOrCombatSkill.OnTick needs one). Mode 2 pre-registers on tick through
    // the protected CanPreRegisterReplacementOnTick override: not hosted.
    if r.class == "ReplacementSkillFixed" && on_tick_allowed(&r.options) {
        return Err("ReplacementSkillFixed _allowReplacementOnTick: tick pre-registration (mode 2) host pending".into());
    }
    if flag(&r.options,"_allowSpRecoveryWhenAffecting")? {return Err("replacement allows recovery while affecting: SP host pending".into());}
    if r.other_classes.iter().any(|c| !crate::component::is_presentation(c) && !matches!(c.as_str(),"ReadySkillEffect"|"AdvancedSelector"|"BlockedOrAdvancedSelector"|"SelectorTrigger"|"AutoLoadBoxRange"|"ConstBoxRange"|"ToggleablePassiveBuffAbility"|"SpRatioToggleChecker")) {
        return Err(format!("replacement extra classes {:?}",r.other_classes));
    }
    ready_abilities(r,bb)?;
    let a=&r.attack;
    if !r.options["_trigger"].is_null() {return Err("replacement special trigger host pending".into());}
    for k in ["_interuptIfTargetDead","_useDynamicAttackType"] {
        if flag(a,k)? {return Err(format!("replacement {k} host pending"));}
    }
    if matches!(r.attack_class.as_str(),"RangedAttack"|"MultiRangedAttack") {
        for k in ["_waitForProjectileInvalid","_fireAttackFinishWhenProjectileInvalid","_emitToInputPosWhenTargetIsInvalid","_emitToInputRootTileWhenTargetIsInvalid"] {
            if flag(a,k)? {return Err(format!("replacement {k} host pending"));}
        }
    }
    let source=int(a,"_selectTargetSource")?;
    if !matches!(source,1|2) {return Err(format!("replacement select source {source} native host pending"));}
    // AbilityStandard.UpdateTargets: null selector skips FindTargets,
    // but still reaches get_alwaysIncludeTarget and canCastWithNoTarget.
    let selector=if a["_selector"].is_null() {None} else {
        let p=crate::prefab::EnemyPrefab{comps:r.selector_comps.clone(),..Default::default()};
        let ability=crate::prefab::Comp{opts:a.as_object().ok_or("replacement attack fields")?.iter().map(|(k,v)|(k.clone(),v.clone())).collect(),..Default::default()};
        Some(Arc::new(crate::selector_runtime::compile_selector(&p,&ability,bb)?))
    };
    let targets=TargetSpec{source,selector,always_include:flag(a,"_alwaysIncludeTarget")?,allow_no_target:flag(a,"_allowNoTarget")?};
    attack_scale(r,bb)?;
    let ranged_repeat=if r.attack_class=="MultiRangedAttack" {
        // current81 16255/1625c/16258/16261: ordinary straight-projectile
        // path only. Other branches own action/buff/target/projectile state.
        for k in ["_waitAttackEventForAllAttacks", "_refreshTimesOnCastStart", "_splitDamage",
            "_onlyFeedActionsToFirstOne", "_onlyFeedActiveBuffToFirstOne", "_onlyFeedActiveBuffToLastOne",
            "_limitToOneTargetAfterFirstRound", "_castToFirstRoundTargetLocationsAtProjectileBirth",
            "_enableMountPointGroup", "_useMultiAdditionalProjectiles", "_fireCreateProjectileEvent"] {
            if flag(a,k)? { return Err(format!("MultiRangedAttack {k} host pending")); }
        }
        for k in ["_additionalProjectile", "_hookTheLastProjectile"] {
            if a[k].as_str()!=Some("") { return Err(format!("MultiRangedAttack {k} host pending")); }
        }
        for k in ["_additionalProjectiles", "_extraProjectileKeys", "_activeBuffs"] {
            if !a[k].as_array().is_some_and(|v|v.is_empty()) { return Err(format!("MultiRangedAttack {k} host pending")); }
        }
        if int(a,"_projectileDestination")?!=0 {return Err("MultiRangedAttack target location host pending".into());}
        let count=match bb("times").map(|v| (v as f32) as f64) {
            Some(v) if v.is_finite() && v>=i32::MIN as f64 && v<=i32::MAX as f64 => (v as i32).wrapping_sub(1).max(0) as u32,
            Some(_) => return Err("MultiRangedAttack times outside native int host".into()),
            None => u32::try_from(int(a,"_additionalTimes")?).map_err(|_|"MultiRangedAttack negative additionalTimes host")?,
        };
        if count>7 {return Err("MultiRangedAttack more than eight spells host pending".into());}
        let delta=bb("hit_interval").or_else(||a["_triggerDelta"].as_f64()).ok_or("MultiRangedAttack trigger delta missing")?;
        if !delta.is_finite() || delta<0.0 {return Err("MultiRangedAttack negative wait host pending".into());}
        Some((count,Fp::from_data(delta)))
    } else {None};
    let multi=r.attack_class=="MultiMeleeAttack" || ranged_repeat.is_some();
    if times>1 && !multi {return Err("replacement multiple hits without native multi-spell host".into());}
    let dtype=match int(a,"_damageType")? {1=>DamageType::Physical,2=>DamageType::Magical,3=>DamageType::True,n=>return Err(format!("replacement damageType {n}"))};
    let rec=r.timing.get(char_id).ok_or_else(||format!("{id}/{char_id}: replacement timing not extracted"))?;
    let projectile=if matches!(r.attack_class.as_str(),"RangedAttack"|"MultiRangedAttack") {
        let key=a["_projectileKey"].as_str().filter(|k|!k.is_empty()).ok_or("replacement projectile key missing")?;
        // A stationary timed projectile (SimpleProjectile without a movement,
        // hits its trace target at the end of its lifetime) flies with speed 0
        // (systems/projectile.rs), as the normal attack's (systems/combat.rs).
        let p=crate::prefab::get().projectiles.get(key);
        if p.is_some_and(|p|p.hit.is_some() || p.lasso.is_some()) {return Err(format!("replacement projectile {key} custom hit host pending"));}
        let speed=p.and_then(|p|p.speed).filter(|s|*s>0.0)
            .or_else(||crate::projectile_motion::stationary_life(key).map(|_|0.0))
            .ok_or_else(||if p.is_some() {format!("replacement projectile {key} movement missing")} else {format!("replacement projectile {key} not extracted")})?;
        Some(Arc::new(crate::nodes::ProjSpec{key:key.into(),speed:Fp::from_data(speed),area:None,actions:Vec::new(),reached_actions:Vec::new(),hits:None}))
    } else {None};
    let reset_cd_strategy=u8::try_from(int(a,"_resetCdStrategy")?).map_err(|_|"replacement reset strategy invalid")?;
    Ok(Profile{reset_cd_strategy,rec,dtype,projectile,recover_target_dead:flag(&r.options,"_recoverSpIfTargetDead")?,multi,ranged_repeat,targets,cancel_empty:flag(&r.options,"_cancelIfSearchTargetFailed")?})
}

fn attack_scale(r:&Replacement, bb:&dyn Fn(&str)->Option<f64>)->Result<Fp,String>{
    let base=r.attack["_atkScale"].as_f64().filter(|n|n.is_finite()&&*n>=0.0).ok_or("replacement atkScale missing/invalid")?;
    let key=r.attack["_atkScaleKey"].as_str().ok_or("replacement atkScaleKey missing")?;
    // AbstractBasicAttack.DoSetData: the authored key is the source,
    // not a rename of every scale-like blackboard entry.
    //  C94-103 explicitly uses GetFloatOrDefault(1.0, authored key),
    // then MergeScale. An absent key in this complete level board has that
    // native default; absent authored fields still refuse above.
    let value=bb(key).unwrap_or(1.0);
    if !value.is_finite()||value<0.0{return Err("replacement attack scale invalid".into());}
    Ok(Fp::from_data(base).mul(Fp::from_data(value)))
}

fn ready_abilities(r:&Replacement,bb:&dyn Fn(&str)->Option<f64>)->Result<Vec<crate::component::CAbility>,String>{
    let refs=r.options["_extraAbilities"].as_array().ok_or("replacement extraAbilities missing")?;
    if refs.is_empty(){
        if r.other_classes.iter().any(|c|matches!(c.as_str(),"ToggleablePassiveBuffAbility"|"SpRatioToggleChecker")){return Err("unreferenced replacement readiness component".into());}
        return Ok(Vec::new());
    }
    let mut comps=Vec::new();
    for reference in refs {
        let (path,class)=reference["$ref"].as_str().and_then(|s|s.rsplit_once('#')).ok_or("replacement extra ability reference")?;
        if class!="ToggleablePassiveBuffAbility" {return Err(format!("replacement extra ability {class} not hosted"));}
        let raw:Vec<_>=r.selector_comps.iter().filter(|c|c.path==path||c.path.starts_with(&format!("{path}/"))).collect();
        if !raw.iter().any(|c|c.path==path&&c.class==class){return Err("replacement extra ability source missing".into());}
        for c in raw {
            if !matches!(c.class.as_str(),"ToggleablePassiveBuffAbility"|"SpRatioToggleChecker")&&!crate::component::is_presentation(&c.class){return Err(format!("replacement readiness component {}",c.class));}
            if c.opts.get("m_Enabled").and_then(Value::as_i64)!=Some(1){return Err("replacement readiness disabled/unknown component".into());}
            if c.class=="ToggleablePassiveBuffAbility" {
                let v=Value::Object(c.opts.iter().map(|(k,v)|(k.clone(),v.clone())).collect());
                for k in ["_isInverseToggle","_setToggleFalseOnDetached","_ignoreIfOwnerDead","_forceAsDmgOrHealAbility"] {
                    if flag(&v,k)?{return Err(format!("replacement readiness {k} Host pending"));}
                }
                if v["_metadata"]["blackboardPrefix"].as_str()!=Some("")||v["_metadata"]["namedAsAlias"].as_str()!=Some(""){return Err("replacement readiness transformed metadata Host pending".into());}
            }
            let value=serde_json::json!({"go_path":c.path,"class":c.class,"kind":c.kind,"fields":c.opts});
            comps.push(crate::prefab::comp_of(&value));
        }
    }
    let p=crate::prefab::EnemyPrefab{comps,..Default::default()};
    let plan=crate::component::compile_operator(&p,&[]);
    if !plan.refused.is_empty(){return Err(format!("replacement readiness: {}",plan.refused.join("; ")));}
    if plan.abilities.len()!=refs.len(){return Err("replacement readiness ability count mismatch".into());}
    let _=bb; // Ready checker is authored with fixed bounds; live SP is read at tick.
    Ok(plan.abilities)
}

/// Whether the native ReplacementSkill attack profile compiles for this
/// skill; an unbound definition uses its unique authored owner.
pub(crate) fn hosts(char_id:Option<&str>,id:&str,times:u32,max_target:u32,bb:&dyn Fn(&str)->Option<f64>)->bool{
    let Some(r)=lookup(&data().replacement,id) else {return false};
    let owner=char_id.or_else(|| (r.timing.len()==1).then(||r.timing.keys().next().unwrap().as_str()));
    owner.is_some_and(|owner| profile(id,owner,times,max_target,bb).is_ok())
}

/// Extend the existing next-attack host only for source shapes the old
/// text classifier could not express. Ordinary legacy shapes keep their path.
pub(crate) fn compile_extended(char_id:Option<&str>,id:&str,lv:&Value)->Option<Result<(crate::buff::AttackMod,crate::opskill::SkillPlan),String>>{
    let r=lookup(&data().replacement,id)?;
    if r.attack["_atkScale"].as_f64()==Some(1.0) && r.attack["_atkScaleKey"].as_str()==Some("atk_scale") && r.options["_extraAbilities"].as_array().is_some_and(|a|a.is_empty()) && lv["rangeId"].is_null() && r.options["_cancelIfSearchTargetFailed"].as_i64()==Some(0){return None;}
    Some((||{
        // [STUB ReplacementSkill] A definition without a bound owner still
        // uses its unique authored owner; do not invent a separate census plan.
        let owner=char_id.or_else(|| (r.timing.len()==1).then(||r.timing.keys().next().unwrap().as_str()))
            .ok_or("replacement extended shape requires unambiguous owner asset")?;
        if lv["duration"].as_f64()!=Some(0.0)||lv["durationType"].as_i64()!=Some(0)||lv["skillType"].as_i64()!=Some(2){return Err("replacement extended duration/trigger type not hosted".into());}
        if int(&r.options,"m_Enabled")?!=1||int(&r.attack,"m_Enabled")?!=1{return Err("replacement extended disabled/unknown component".into());}
        for key in ["_canCastWithNoSp","_canSilenced","_canUseInAbnormalState","_useEscapeTime","_earlySkillFinishAtAttackFinished","_stopAffectOnInterrupt","_playSkillBeginAnim","_useFaceVector","_limitGlobalTriggerTime","_writeDurationToAttackBlackboard"] {
            if flag(&r.options,key)?{return Err(format!("replacement extended {key} Host pending"));}
        }
        for key in ["_beginAnimValidator","_availableValidator"] {if !r.options[key].is_null(){return Err(format!("replacement extended {key} Host pending"));}}
        for key in ["_extraAttackBlackboardModeIndices","_extraRangeIdModeIndices"] {if !r.options[key].as_array().is_some_and(|a|a.is_empty()){return Err(format!("replacement extended {key} Host pending"));}}
        if !matches!(r.attack_class.as_str(),"MeleeAttack"|"MultiMeleeAttack"){return Err("replacement extended ranged attack Host pending".into());}
        for key in ["_splitDamage","_refreshTimesOnCastStart","_refreshTimesOnCheckAnotherSpell","_refreshInputTargetOnCheckSpell","_onlyFeedActiveBuffToLastOne","_onlyFeedActiveBuffToFirstOne","_deliveryParaWhenReplaceActionNode","_elementDamageType","_extraDamageType","_alwaysPutIncludeTargetFirst"] {
            if int(&r.attack,key)?!=0{return Err(format!("replacement extended {key} Host pending"));}
        }
        if !r.attack["_activeBuffs"].as_array().is_some_and(|a|a.is_empty()) {return Err("replacement extended active damage Buff Host pending".into());}
        for key in ["_triggerDelta","_minPostDelay","_epDamageRatio"] {
            if r.attack[key].as_f64()!=Some(0.0){return Err(format!("replacement extended {key} Host pending"));}
        }
        if r.attack_class=="MultiMeleeAttack"&&int(&r.attack,"_waitAttackEventForAllAttacks")?!=1{return Err("replacement extended multiple attacks without source hit events".into());}
        let sp=&lv["spData"];
        if !matches!(sp["spType"].as_i64(),Some(1|2|4))||sp["maxChargeTime"].as_u64().is_none_or(|n|n==0||n>u32::MAX as u64){return Err("replacement extended SP type/charges missing or invalid".into());}
        for key in ["spCost","initSp","increment"] {if sp[key].as_f64().is_none_or(|n|!n.is_finite()||n<0.0){return Err(format!("replacement extended SP {key} invalid"));}}
        for item in lv["blackboard"].as_array().ok_or("replacement blackboard missing")? {
            if item["key"].as_str().is_none_or(|s|s.is_empty())||item["value"].as_f64().is_none_or(|n|!n.is_finite())||item["valueStr"].as_str().is_some_and(|s|!s.is_empty()){return Err("replacement blackboard operand missing/invalid".into());}
        }
        let bb=crate::skill::blackboard(&lv["blackboard"]);
        let reads=std::cell::RefCell::new(std::collections::BTreeSet::new());
        let get=|key:&str|{let value=bb.get(&key.to_ascii_lowercase()).copied();if value.is_some(){reads.borrow_mut().insert(key.to_ascii_lowercase());}value};
        let scale=attack_scale(r,&get)?;
        let times=if matches!(r.attack_class.as_str(),"MultiMeleeAttack"|"MultiRangedAttack") {
            let n=get("times").unwrap_or((int(&r.attack,"_additionalTimes")?+1) as f64);
            if !n.is_finite()||n.fract()!=0.0||!(1.0..=8.0).contains(&n){return Err("replacement spell count outside supported source shape".into());}n as u32
        }else{1};
        let max=get("max_target").unwrap_or(1.0);
        if !max.is_finite()||max.fract()!=0.0||!(1.0..=128.0).contains(&max){return Err("replacement target count invalid".into());}
        let profile=profile(id,owner,times,max as u32,&get)?;
        crate::attack_timing::compile(Some(profile.rec),false)?;
        let ready=ready_abilities(r,&get)?;
        let mut modes=Vec::new();
        for a in &ready {
            if let crate::component::CKind::Toggle{buffs,unmanaged,..}=&a.kind {
                for b in buffs.iter().chain(unmanaged){if let Some(g)=&b.graph{g.switch_modes(&mut modes);}}
            }
        }
        modes.retain(|&m|m!=0);modes.sort_unstable();modes.dedup();
        if modes.len()>1{return Err("replacement readiness has multiple nondefault modes".into());}
        let mode=modes.first().map(|&m|{
            crate::opcomp::data().modes.get(owner).and_then(|v|v.get(m as usize)).cloned().map(|name|(m,name)).ok_or("replacement readiness mode source missing")
        }).transpose()?;
        if let Some(range)=lv["rangeId"].as_str(){
            if mode.is_none()||fixed_grid(range).is_none(){return Err("replacement range change requires source readiness mode and fixed grid".into());}
            if !r.selector_comps.iter().any(|c|c.class=="ConstBoxRange"&&c.opts.get("_rangeId").and_then(Value::as_str)==Some(range)){return Err("replacement skill range differs from source selector".into());}
        }
        if let Some(k)=bb.keys().find(|k|!reads.borrow().contains(*k)){return Err(format!("replacement blackboard {k} has no source consumer"));}
        let am=crate::buff::AttackMod{scale,times,max_target:max as u32,dtype:Some(profile.dtype)};
        crate::skill::text_assert_scale_key(lv,&crate::skill::Family::NextAttack(am),r.attack["_atkScaleKey"].as_str().ok_or("replacement scale key")?)?;
        Ok((am,crate::opskill::SkillPlan{ready_abilities:ready,mode,recover_sp_when_affecting:Some(flag(&r.options,"_allowSpRecoveryWhenAffecting")?),..Default::default()}))
    })())
}

#[cfg(all(test, feature = "repo-tests"))]
mod p001_tests {
    use super::*;
    #[test]
    fn extracted_skill_default_requires_real_root_scalar() {
        let raw=serde_json::json!({"components":[{"kind":"skill","class":"PassiveSkill","fields":{"_defaultModeIndex":-1}}]});
        assert_eq!(extracted_default_index(&raw).unwrap(),-1);
        let mut missing=raw.clone();missing["components"][0]["fields"]=serde_json::json!({});
        assert!(extracted_default_index(&missing).is_err());
        missing["components"][0]["class"]=serde_json::json!("UnknownSkill");
        assert!(extracted_default_index(&missing).is_err());
    }
}
