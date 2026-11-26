//! Shared Character/Token hosts required by predefined devices (bit 4).
//!
//! Prefab keys are data inputs only. The executable rules below are the
//! native node/skill classes, shared by every matching asset.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::attributes::Attr;
use crate::backend::Mech;
use crate::battle::Battle;
use crate::data::{GameData, OperatorTemplate, PredefinedInst};
use crate::event::{Kind, Payload, Sink};
use crate::fp::Fp;
use crate::nodes::Role;
use crate::systems::nodes::Ctx;
use crate::world::Uid;

pub const NODE_KINDS: &[&str] = &["ModifyMaxCost", "ModifyCharacterLimit"];

/// Modifier.SharedFlagIndex.IS_ENVIRONMENT_DAMAGE (index 5, fields token
/// 04013651). Other explicit flags can be added as their consumers land.
pub const ENVIRONMENT_DAMAGE: u32 = 1 << 5;

pub fn shared_flag(name: &str) -> Option<u32> {
    match name {
        "IS_ENVIRONMENT_DAMAGE" => Some(ENVIRONMENT_DAMAGE),
        //  L91-109 and: indices4/3, independent of SKIP.
        "DAMAGE_IS_UNDEADABLE_THIS_TIME" => Some(crate::systems::damage::DAMAGE_UNDEADABLE),
        "DAMAGE_WITHOUT_MODIFY" => Some(crate::systems::damage::DAMAGE_WITHOUT_MODIFY),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TrapOp {
    MaxCost { source: Role, delta: i64, clamp_current: bool },
    CharacterLimit { source: Role, delta: i64, side_from_source: bool },
}

/// Bind native integer keys without inventing a missing value. Native
/// GetIntOrDefault uses zero when absent; the optional `default` is explicit.
fn int_key(bb: &dyn Fn(&str) -> Option<f64>, key: &str, default: i64) -> Result<i64, String> {
    match bb(key) {
        None => Ok(default),
        Some(v) if v.is_finite() && v >= i32::MIN as f64 && v <= i32::MAX as f64 => Ok(v.floor() as i64),
        Some(v) => Err(format!("{key}: invalid native int {v}")),
    }
}

pub fn compile_node(class: &str, a: &Value, bb: &dyn Fn(&str) -> Option<f64>) -> Result<TrapOp, String> {
    let source = crate::nodes::role(&a["_sourceType"], &format!("{class} _sourceType"))?;
    match class {
        // 假设： Node bodies / and controller
        // entry points/fc79 and SetMaxCost are read;
        // ELF0xcbbafd8 is max_cost. _DoApplyGlobalModifier's
        // FP/register reconstruction and global callbacks remain open.
        "ModifyMaxCost" => {
            let v = int_key(bb, "max_cost", 0)?;
            let minus = a["_isMinus"] == true;
            Ok(TrapOp::MaxCost { source, delta: if minus { -v } else { v }, clamp_current: minus && a["_ensureCurCostNotExceedMax"] == true })
        }
        "ModifyCharacterLimit" => {
            let key = a["_blackboardKey"].as_str().filter(|s| !s.is_empty()).ok_or("ModifyCharacterLimit empty key (native false)")?;
            let v = int_key(bb, key, 0)?;
            Ok(TrapOp::CharacterLimit { source, delta: if a["_isMins"] == true { -v } else { v }, side_from_source: a["_getPlayerSideSource"] == true })
        }
        _ => Err(format!("unknown trap node {class}")),
    }
}

/// Bind a predefined Character's actual skill. `raw` and `skill_raw` are
/// extracted native prefab entities, not a behaviour allowlist.
pub(crate) fn compile_predefined_skill(
    data: &GameData,
    inst: &PredefinedInst,
    t: &mut OperatorTemplate,
    raw: &Value,
    skill_raw: Option<&Value>,
) -> Result<(), String> {
    compile_predefined_skill_with_runes(data,inst,t,raw,skill_raw,&[])
}

pub(crate) fn compile_predefined_skill_with_runes(
    data:&GameData,inst:&PredefinedInst,t:&mut OperatorTemplate,raw:&Value,skill_raw:Option<&Value>,runes:&[Value],
) -> Result<(), String> {compile_predefined_skill_with_runes_in_map(data,inst,t,raw,skill_raw,runes,None)}

pub(crate) fn compile_predefined_skill_with_runes_in_map(
    data:&GameData,inst:&PredefinedInst,t:&mut OperatorTemplate,raw:&Value,skill_raw:Option<&Value>,runes:&[Value],map_data:Option<&Value>,
)->Result<(),String>{
    let ch = &data.character_table[&inst.key];
    let Some(sid) = ch["skills"][inst.skill_index.max(0) as usize]["skillId"].as_str() else {
        if inst.raw["overrideSkillBlackboard"].as_array().is_some_and(|a| !a.is_empty()) {
            return Err("overrideSkillBlackboard without main SkillData (native null exception)".into());
        }
        return Ok(());
    };
    {}
    let source_lv = &data.skill_table[sid]["levels"][inst.main_skill_lvl.max(1) as usize - 1];
    if source_lv.is_null() { return Err(format!("{sid}: missing skill level")); }
    // BattleController._CreatePredefinedCharacter converts and
    // applies OverrideMainSkillBlackboardIfExist before factory
    // creation or SkillData.isValid. Preserve both native DataPair values.
    let mut overridden = override_skill_blackboard(source_lv, &inst.raw["overrideSkillBlackboard"])?;
    {
        let meta=crate::character_runes::CharacterMeta::from_table(&inst.key,ch)?;
        crate::character_runes::RunePlan::compile_in_map(runes,map_data).preprocess_skill_level(&meta,&mut overridden)?;
    }
    // Character._PreprocessSkill calls InitIfNot before isValid;
    // this follows the earlier per-instance override, even for null prefab.
    let duration = overridden["duration"].as_f64().ok_or("skill duration")?;
    let initialized = if duration >= 0.0 {
        // 假设： fixed duration literal's name; the write and
        // its ordering are explicit in and.
        override_skill_blackboard(&overridden, &json!([{"key":"duration","value":duration,"valueStr":null}]))?
    } else { overridden };
    let lv = &initialized;
    let _strings = crate::component::AbilityBbStr::set(lv["blackboard"].as_array().into_iter().flatten().filter_map(|b| {
        Some((b["key"].as_str()?.to_ascii_lowercase(), b["valueStr"].as_str()?.to_string()))
    }).collect());
    let passive = lv["skillType"].as_i64() == Some(0) && lv["spData"]["spType"].as_i64() == Some(8);
    if lv["prefabId"].as_str().is_none_or(str::is_empty) {
        // SkillData.get_isValid checks only a nonempty prefabId;
        // BattleController.CreateSkill otherwise returns null,
        // and Character._AssignSkill returns without assigning.
        t.skill = None;
        t.skill_switch = None;
        t.refusals.retain(|(m, _)| *m != Mech::SkillCastOther);
        return Ok(());
    }
    let skill_raw = skill_raw.ok_or_else(|| format!("{sid}: missing skill prefab binding"))?;
    if lv["durationType"].as_i64() != Some(0) { return Err(format!("{sid}: durationType")); }
    let comps = skill_raw["components"].as_array().ok_or_else(|| format!("{sid}: components"))?;
    if comps.iter().any(|c| c["class"] == "AppearSkill") {
        let plan = crate::predefined_summon::compile(skill_raw, lv)?;
        if plan.switch_state {for key in [&plan.begin_key,&plan.begin_key_down] {crate::predefined_summon::begin_seconds(&inst.key,key)?;}}
        if let Some(ability)=&plan.passive {t.comp_talents.push(ability.clone());}
        // AppearSkill.OnInit attaches the primary ability before OnBorn.
        // Its cast is separate: never replace the native passive Buff graph.
        let recover_sp=plan.recover_sp;
        t.skill = Some(skill_def(sid, lv, crate::opskill::SkillPlan {
            predefined_summon: Some(Arc::new(plan)), recover_sp_when_affecting:Some(recover_sp), infinite: true, ..Default::default()
        }, Fp::ZERO)?);
        t.skill_switch = None;
        t.refusals.retain(|(m, _)| *m != Mech::SkillCastOther);
        return Ok(());
    }
    if crate::predefined_animated::skill(sid,lv,t,skill_raw)? {return Ok(());}
    if passive || comps.iter().any(|c|c["class"]=="PassiveSkill") { return compile_passive_skill(sid, lv, t, skill_raw); }
    if comps.iter().any(|c| c["class"] == "ActiveAbilityWrapper") {
        return compile_wrapped_skill(sid, lv, t, skill_raw, false);
    }
    // T09a: a predefined token's active skill (sktok_ore) -- CastSkill casts
    // one AnimatedActionToTargetAbility, whose `_activeBuffs` go to the
    // AdvancedSelector targets (AbilityStandard.OnCastOnTarget ).
    // T09a: a predefined token's active skill (sktok_ballis) -- CastSkill
    // casts one RangedAttack with no target, whose projectile flies straight
    // along the caster's facing (kinds: SimpleProjectile / FarthestPointMovement
    // / HitBehaviour; data projectiles[key].hit.on_reach=false).
    if lv["skillType"].as_i64() == Some(2)
        && comps.iter().any(|c| c["class"] == "RangedAttack")
    {
        return compile_token_line_skill(sid, lv, t, skill_raw);
    }
    if lv["skillType"].as_i64() == Some(2)
        && comps.iter().any(|c| c["class"] == "AnimatedActionToTargetAbility")
    {
        return compile_token_target_skill(sid, lv, t, skill_raw);
    }
    // T10a: a predefined token's CastSkillWithCost + MeleeAttack skill
    // (sktok_emp); its ActionToOwner ON_CAST_END withdraws the token.
    if comps.iter().any(|c| c["class"] == "CastSkillWithCost")
        && comps.iter().any(|c| c["class"] == "MeleeAttack")
    {
        return compile_token_melee_skill(sid, lv, t, skill_raw);
    }
    if lv["skillType"].as_i64() != Some(1) { return Err(format!("{sid}: unsupported active skill controller")); }
    let cast_raw = comps.iter().find(|c| c["class"] == "CastSkillWithCost").ok_or_else(|| format!("{sid}: unsupported skill class"))?;
    let ability_raw = comps.iter().find(|c| c["class"] == "ActiveBuffAbility").ok_or_else(|| format!("{sid}: no ActiveBuffAbility"))?;
    for c in comps {
        let class = c["class"].as_str().ok_or("skill class missing")?;
        if !matches!(class, "CastSkillWithCost" | "ActiveBuffAbility") && !crate::component::is_presentation(class) {
            return Err(format!("{sid}: unsupported skill component {class}"));
        }
    }
    let cast = crate::prefab::comp_of(cast_raw);
    let ability = crate::prefab::comp_of(ability_raw);
    const CAST_READ: &[&str] = &[
        "_maxTriggerTime", "_hidden", "_showSpBarEvenHidden", "_playCharWordVoice", "_canCastDuringBorn", "_canSwitchDuringBorn",
        "_defaultModeIndex", "_attackBlackboardModeIndex", "_rangeIdModeIndex", "_rangeIdUsageType", "_switchToState", "_allowNoTarget",
        "_playSkillBeginAnim", "_beginAnim", "_beginAnimDown", "_beginEffect",
    ];
    for (k, v) in &cast.opts {
        if !CAST_READ.contains(&k.as_str()) { return Err(format!("{sid}: CastSkillWithCost {k}={v}")); }
    }
    if cast.opt_i64("_maxTriggerTime") != -1 { return Err(format!("{sid}: finite maxTriggerTime")); }
    if cast.opt_i64("_defaultModeIndex") > 0 || cast.opt_i64("_playSkillBeginAnim") != 0 {
        return Err(format!("{sid}: default mode / begin animation"));
    }
    const ABILITY_READ: &[&str] = &[
        "_attachPassiveBuffsOnDummy", "_waitForAttackEvent", "_resetCdStrategy", "_resetCdStrategy", "_waitForCasting", "_preDelay", "_escapeTime",
    ];
    for (k, v) in &ability.opts {
        if !ABILITY_READ.contains(&k.as_str()) { return Err(format!("{sid}: ActiveBuffAbility {k}={v}")); }
    }
    if ability.opt_i64("_waitForCasting") != 0 || ability.opt_f64("_preDelay") != 0.0 || ability.opt_f64("_escapeTime") != 0.0 {
        return Err(format!("{sid}: animated ActiveBuffAbility"));
    }
    if ability.buffs.keys().any(|k| k != "_buffs") { return Err(format!("{sid}: passive skill buffs")); }
    let bb = crate::skill::blackboard(&lv["blackboard"]);
    // CastSkillWithCost.OnInit:49-56; ELF0xcbb27e0 is "cost".
    let cost = int_key(&|k| bb.get(k).copied(), "cost", 0)?.max(0);
    let mut reads = BTreeSet::from(["cost".to_string(), "duration".to_string()]);
    let mut buffs = Vec::new();
    let mut mode = None;
    let mut restart = false;
    for b in ability.buffs.get("_buffs").into_iter().flatten() {
        let read = std::cell::RefCell::new(BTreeSet::new());
        let get = |k: &str| { read.borrow_mut().insert(k.to_ascii_lowercase()); bb.get(&k.to_ascii_lowercase()).copied() };
        let Some(cb) = crate::component::bind_buff(b, &get, false, true)? else { continue };
        reads.extend(read.into_inner());
        if !cb.program.is_empty() { return Err(format!("{sid}: C3 skill program")); }
        if let Some(g) = cb.graph.as_ref() {
            for (_, ops) in &g.events {
                for op in ops {
                    match op {
                        crate::nodes::Op::SwitchMode { at: Role::Target | Role::Source, mode: m, restart: r } => {
                            if *m != 0 {
                                if mode.is_some_and(|old| old != *m) { return Err(format!("{sid}: conflicting modes")); }
                                mode = Some(*m);
                            }
                            restart |= *r;
                        }
                        crate::nodes::Op::Trap(TrapOp::CharacterLimit { .. }) => {}
                        other => return Err(format!("{sid}: unsupported skill graph {other:?}")),
                    }
                }
            }
        }
        buffs.push(cb);
    }
    if buffs.is_empty() { return Err(format!("{sid}: no skill buffs")); }
    let root = raw["components"].as_array().and_then(|a| a.iter().find(|c| c["kind"] == "unit")).ok_or("no unit root")?;
    let modes = root["fields"]["_modes"].as_array().ok_or("unit _modes")?;
    let mut mode_name = None;
    if let Some(m) = mode {
        let r = modes.get(m as usize).and_then(|v| v["$ref"].as_str()).ok_or_else(|| format!("{sid}: mode {m} outside _modes"))?;
        let (path, class) = r.split_once('#').ok_or("mode reference")?;
        let mc = raw["components"].as_array().and_then(|a| a.iter().find(|c| c["go_path"] == path && c["class"] == class)).ok_or("mode binding missing")?;
        let f = &mc["fields"];
        if !f["_attack"].is_null() || !f["_combat"].is_null() || !f["_attackTrigger"].is_null() {
            return Err(format!("{sid}: switched mode has an unsupported attack"));
        }
        mode_name = Some((m, path.rsplit('/').next().unwrap_or(path).to_string()));
    }
    if let Some(k) = bb.keys().find(|k| !reads.contains(*k)) { return Err(format!("{sid}: unused blackboard {k}")); }
    let duration = Fp::from_data(lv["duration"].as_f64().ok_or("skill duration")?);
    let infinite = duration <= Fp::ZERO;
    if infinite && buffs.iter().any(|b| b.life.is_some()) { return Err(format!("{sid}: finite buff on infinite skill")); }
    let sp = &lv["spData"];
    let (text, _, missing) = crate::skill::render(lv["description"].as_str().unwrap_or(""), &bb);
    let plan = crate::opskill::SkillPlan { required_cost: Some(cost), buffs, mode: mode_name.clone(), restart, infinite, switch_state: cast.opt_i64("_switchToState") != 0, ..Default::default() };
    t.skill = Some(crate::skill::SkillDef {
        native_blackboard: crate::active_buff_lifetime::initialized_skill_board(lv), original_blackboard: bb.clone(), skill_id: sid.to_string(), prefab_id: Some(crate::skill::level_prefab_id(lv)?.ok_or("valid skill has no prefabId")?.to_string()), skill_type: crate::skill::SkillType::Manual, duration_type: 0, duration,
        sp_type: sp["spType"].as_i64().ok_or("skill spType")?,
        sp_cost: Fp::from_data(sp["spCost"].as_f64().ok_or("skill spCost")?),
        init_sp: Fp::from_data(sp["initSp"].as_f64().ok_or("skill initSp")?),
        increment: Fp::from_data(sp["increment"].as_f64().ok_or("skill increment")?),
        max_charge: sp["maxChargeTime"].as_u64().unwrap_or(1).max(1) as u32,
        family: crate::skill::Family::Prefab { switch: mode.is_some() }, text, text_unresolved: missing,
        range_id: None, hit_cc: Default::default(), prefab: Some(Arc::new(plan)), refusal: None,
    });
    t.skill_switch = mode_name;
    t.refusals.retain(|(m, _)| *m != Mech::SkillCastOther);
    Ok(())
}

/// Blackboard.Assign(IList<DataPair>) / _AssignInternal.
/// An empty destination copies the list; otherwise matching keys replace
/// the whole pair in place and new keys append, in source order.
pub(crate) fn override_skill_blackboard(level: &Value, overrides: &Value) -> Result<Value, String> {
    let mut out = level.clone();
    let Some(overrides) = overrides.as_array() else {
        if overrides.is_null() { return Ok(out); }
        return Err("overrideSkillBlackboard is not a DataPair list".into());
    };
    if overrides.is_empty() { return Ok(out); }
    let mut entries = out["blackboard"].as_array().cloned().unwrap_or_default();
    for b in overrides {
        let key = b["key"].as_str().ok_or("overrideSkillBlackboard pair missing key")?;
        if !key.is_ascii() { return Err(format!("non-ASCII Blackboard key {key}")); }
        if b["value"].as_f64().is_none() || !(b["valueStr"].is_null() || b["valueStr"].is_string()) {
            return Err(format!("overrideSkillBlackboard invalid DataPair {key}"));
        }
    }
    if entries.is_empty() { entries.extend(overrides.iter().cloned()); }
    else {
        for b in overrides {
            let key = b["key"].as_str().unwrap();
            if let Some(existing) = entries.iter_mut().find(|v| v["key"].as_str().is_some_and(|k| k.eq_ignore_ascii_case(key))) { *existing = b.clone(); }
            else { entries.push(b.clone()); }
        }
    }
    out["blackboard"] = Value::Array(entries);
    Ok(out)
}

fn validate_container(sid: &str, cast: &crate::prefab::Comp, passive: bool) -> Result<(), String> {
    for k in cast.opts.keys() {
        if !matches!(k.as_str(), "_maxTriggerTime" | "_hidden" | "_showSpBarEvenHidden" | "_playCharWordVoice" | "_playCharWordWithPassiveType" | "_canCastDuringBorn" | "_canSwitchDuringBorn" | "_defaultModeIndex" | "_attackBlackboardModeIndex" | "_rangeIdModeIndex" | "_rangeIdUsageType" | "_switchToState" | "_allowNoTarget") && !(passive && k == "_attachInDummy") {
            return Err(format!("{sid}: {} {k}", cast.class));
        }
    }
    if cast.opt_i64("_maxTriggerTime") != -1 || cast.opt_i64("_defaultModeIndex") > 0 {
        return Err(format!("{sid}: trigger-count / default-mode controller"));
    }
    Ok(())
}

pub(crate) fn skill_def(sid: &str, lv: &Value, plan: crate::opskill::SkillPlan, duration: Fp) -> Result<crate::skill::SkillDef, String> {
    let sp = &lv["spData"];
    let bb = crate::skill::blackboard(&lv["blackboard"]);
    let (text, _, missing) = crate::skill::render(lv["description"].as_str().unwrap_or(""), &bb);
    let skill_type = match lv["skillType"].as_i64() {
        Some(0) => crate::skill::SkillType::Passive,
        Some(1) => crate::skill::SkillType::Manual,
        Some(2) => crate::skill::SkillType::Auto,
        _ => return Err(format!("{sid}: missing skillType")),
    };
    Ok(crate::skill::SkillDef {
        native_blackboard: crate::active_buff_lifetime::initialized_skill_board(lv), original_blackboard: crate::skill::blackboard(&lv["blackboard"]), skill_id: sid.into(), prefab_id: Some(crate::skill::level_prefab_id(lv)?.ok_or("valid skill has no prefabId")?.to_string()), skill_type, duration_type: 0, duration,
        sp_type: sp["spType"].as_i64().ok_or("skill spType")?,
        sp_cost: Fp::from_data(sp["spCost"].as_f64().ok_or("skill spCost")?),
        init_sp: Fp::from_data(sp["initSp"].as_f64().ok_or("skill initSp")?),
        increment: Fp::from_data(sp["increment"].as_f64().ok_or("skill increment")?),
        max_charge: sp["maxChargeTime"].as_u64().unwrap_or(1).max(1) as u32,
        family: crate::skill::Family::Prefab { switch: plan.mode.is_some() }, text, text_unresolved: missing,
        range_id: lv["rangeId"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
        hit_cc: Default::default(), prefab: Some(Arc::new(plan)), refusal: None,
    })
}

fn reject_skill_prefix(sid: &str, raw: &Value) -> Result<(), String> {
    for c in raw["components"].as_array().into_iter().flatten() {
        if c["fields"]["_metadata"]["blackboardPrefix"].as_str().is_some_and(|s| !s.is_empty()) {
            return Err(format!("{sid}: ability blackboard prefix on {}", c["class"]));
        }
    }
    Ok(())
}

fn compile_passive_skill(sid: &str, lv: &Value, t: &mut OperatorTemplate, raw: &Value) -> Result<(), String> {
    reject_skill_prefix(sid, raw)?;
    let p = crate::predefined_assets::prefab(raw);
    let container = p.comps.iter().find(|c| c.class == "PassiveSkill").ok_or_else(|| format!("{sid}: passive controller is not PassiveSkill"))?;
    validate_container(sid, container, true)?;
    let bb = crate::skill::blackboard(&lv["blackboard"]);
    let root = p.at(&container.path).find(|c| c.kind == "ability").ok_or_else(||format!("{sid}: PassiveSkill ability missing"))?;
    let mut abilities=Vec::new();
    bind_passive_children(&p,root,&|k|bb.get(&k.to_ascii_lowercase()).copied(),&mut abilities)?;
    // PassiveSkill.OnInit attaches its real ability once. Keep
    // the passive SkillDef, but there is no active cast or synthetic mode.
    t.comp_talents.extend(abilities);
    t.skill = Some(skill_def(sid, lv, crate::opskill::SkillPlan { infinite: true, ..Default::default() }, Fp::ZERO)?);
    t.skill.as_mut().unwrap().skill_type=crate::skill::SkillType::Passive;
    t.skill_switch = None;
    t.refusals.retain(|(m, _)| *m != Mech::SkillCastOther);
    Ok(())
}

// Passive parallel groups attach exactly their declared children. Bind the
// complete graph before publishing any effects, using the shared group guard.
fn bind_passive_children(p:&crate::prefab::EnemyPrefab,a:&crate::prefab::Comp,bb:&dyn Fn(&str)->Option<f64>,out:&mut Vec<crate::component::CAbility>)->Result<(),String>{
    if a.class!="AbilityParallelGroup" {
        out.push(crate::component::bind_predefined_skill_ability(p,a,bb)?);
        return Ok(());
    }
    let here:Vec<_>=p.at(&a.path).collect();
    crate::component::parallel_group_passive(p,a,&a.path,&here)?;
    for r in a.opts["_abilities"].as_array().ok_or("parallel children missing")? {
        let (path,class)=r["$ref"].as_str().and_then(|r|r.split_once('#')).ok_or("parallel child reference missing")?;
        let child=p.at(path).find(|c|c.class==class).ok_or("parallel child missing")?;
        bind_passive_children(p,child,bb,out)?;
    }
    Ok(())
}

/// T09a: the CastSkill fields shared by both token cast shapes.
fn validate_token_cast(sid: &str, cast: &crate::prefab::Comp) -> Result<(), String> {
    const CAST_READ: &[&str] = &[
        "_maxTriggerTime", "_defaultModeIndex", "_attackBlackboardModeIndex", "_rangeIdModeIndex", "_rangeIdUsageType",
        "_switchToState", "_canUseInAbnormalState", "_canCastWithNoSp", "_checkHasTargetBeforeDoCast", "_useTriggerInManualMode",
        "_onlyAvailableWhenTokenValid", "_recoverSpIfNoTarget", "_skipSpCheckInSkillState", "_writeDurationToAttackBlackboard",
        "_extraAbilities", "_extraAttackBlackboardModeIndices", "_extraRangeIdModeIndices", "_rangeToShow", "_availableValidator",
        "_trigger", "_beginAnimValidator", "_beginAnim", "_beginAnimDown", "_beginEffect", "_canCastDuringBorn", "_canSwitchDuringBorn",
        "_canSilenced", "_earlySkillFinishAtAttackFinished", "_earlyVoice", "_forceToShowRange", "_forceUseBaseShowRange",
        "_hasUniStackColor", "_hidden", "_hideHudSkillStackCount", "_hideRangeToShow", "_hideSkillStackCount", "_isRemoteControlled",
        "_playCharWordVoice", "_playCharWordWithPassiveType", "_playSkillBeginAnim", "_resetAbilityCooldownWhenCastEnd",
        "_shouldCastLikeAttack", "_showProgressToNext", "_showSpAsBulletMode", "_showSpBarEvenHidden", "_showSpRatioAsProgress",
        "_stopAffectOnInterrupt", "_uninterruptibleOnAbilityPredelay", "_useEscapeTime", "_useFaceVector", "_attachSignalIds",
        "_allowNoTarget",
    ];
    for k in cast.opts.keys() {
        if !CAST_READ.contains(&k.as_str()) {
            return Err(format!("{sid}: CastSkill {k}"));
        }
    }
    if cast.opt_i64("_maxTriggerTime") != -1
        || cast.opt_i64("_defaultModeIndex") != -1
        || cast.opt_i64("_attackBlackboardModeIndex") != -1
        || cast.opt_i64("_rangeIdModeIndex") != -1
        || cast.opt_i64("_canUseInAbnormalState") != 0
        || cast.opt_i64("_canCastWithNoSp") != 0
        || cast.opt_i64("_checkHasTargetBeforeDoCast") != 0
        || cast.opt_i64("_useTriggerInManualMode") != 0
        || cast.opt_i64("_onlyAvailableWhenTokenValid") != 0
        || cast.opt_i64("_recoverSpIfNoTarget") != 0
        || cast.opt_i64("_skipSpCheckInSkillState") != 0
        || cast.opt_i64("_writeDurationToAttackBlackboard") != 0
    {
        return Err(format!("{sid}: CastSkill option outside the read cast rules"));
    }
    for k in ["_extraAbilities", "_extraAttackBlackboardModeIndices", "_extraRangeIdModeIndices"] {
        if cast.opts.get(k).is_some_and(|v| v.as_array().is_none_or(|a| !a.is_empty())) {
            return Err(format!("{sid}: CastSkill {k}"));
        }
    }
    Ok(())
}

/// T09a: a predefined token's `CastSkill` + `AnimatedActionToTargetAbility`
/// skill (sktok_ore). CastSkill.DoCast selects the target through
/// the ability (+0x350 AbilityStandard.CastToTarget /
/// +0x360 CastDirectly ); AbilityStandard._DoCast waits `_preDelay`,
/// calls DoCastOnTargets and applies each `_activeBuffs` entry on
/// the target with the owner as source (OnCastOnTarget ).
///
/// Selector: `AdvancedSelector.ValidateTarget` / OnPostFilter
///  do not read `_abnormalFlag` (+0xc4) or `_excludeAbnormalFlag`
/// (+0xdc): the only reader is `get_abnormalFlag`, and no method
/// in this class calls it. The ctor writes 0x2e (46, E_NUM,
/// the count sentinel) as the default, so 46 means "not filtered"; other
/// values have no read path here and refuse.
fn compile_token_target_skill(sid: &str, lv: &Value, t: &mut OperatorTemplate, skill_raw: &Value) -> Result<(), String> {
    let mut p = crate::predefined_assets::prefab(skill_raw);
    let literal_bb=crate::skill::blackboard(&lv["blackboard"]);
    if literal_bb.contains_key("damage")&&literal_bb.contains_key("damage_scale") {
        // [STUB AnimatedActionToTargetAbility] "周围" has no written radius;
        // assume the surrounding eight tiles (1.5-tile circle).
        for c in &p.comps {if c.class=="PhysicsRange" {p.physics_ranges.insert(c.path.clone(),crate::prefab::CircleRangePrefab{radius:Some(1.5),..Default::default()});}}
    }
    let cast = p.comps.iter().find(|c| c.class == "CastSkill").ok_or_else(|| format!("{sid}: no CastSkill"))?;
    let ability = p.comps.iter().find(|c| c.class == "AnimatedActionToTargetAbility").ok_or_else(|| format!("{sid}: no AnimatedActionToTargetAbility"))?;
    // Self-target animated activation with owner Buffs (all three power
    // armor assets). BuffDuringCastingFixed owns the exact returned UIDs;
    // its finish graph summons the authored branch and withdraws the shell.
    if p.comps.iter().any(|c|c.class=="BuffDuringCastingFixed") {
        validate_token_cast(sid,cast)?;
        for c in &p.comps {
            if !matches!(c.class.as_str(),"CastSkill"|"AnimatedActionToTargetAbility"|"BuffDuringCastingFixed"|"SelfSelector"|"SelectorTrigger") {
                return Err(format!("{sid}: self activation component {} unsupported",c.class));
            }
        }
        if ability.opt_i64("_selectTargetSource")!=2 || ability.opt_i64("_selectTargetTiming")!=0
            || ability.opt_f64("_preDelay")!=0. || ability.opt_f64("_escapeTime")!=0.
            || ability.buffs.values().any(|b|!b.is_empty()) || !ability.nodes.is_empty()
            || ability.actions.as_ref().is_some_and(|v|!v.is_null()&&v.as_array().is_none_or(|a|!a.is_empty())) {
            return Err(format!("{sid}: self activation target/payload unsupported"));
        }
        let bb=crate::skill::blackboard(&lv["blackboard"]);let get=|k:&str|bb.get(&k.to_ascii_lowercase()).copied();
        let selector=crate::selector_runtime::compile_selector(&p,ability,&get)?;
        if !selector.self_only {return Err(format!("{sid}: owner activation requires SelfSelector"));}
        let trigger=p.comps.iter().find(|c|c.class=="SelectorTrigger").ok_or("owner activation trigger missing")?;
        if trigger.opt_i64("_keepTarget")!=0||trigger.opt_i64("_minTargetNum")!=1||trigger.opt_i64("_overrideSearchTargetTick")!=-1 {
            return Err("owner activation trigger options unsupported".into());
        }
        let during=crate::enemy_casting_buff::compile(&p,&ability.path,&get)?.into_iter().map(|b|
            crate::opskill::DuringAbility{start:b.start,end:b.end,clear_on_cast_end:true,buffs:b.buffs}).collect();
        let plan=crate::opskill::SkillPlan{during,cast:Some(crate::opskill::TokenCast{
            min_targets:1,selector:Some(Arc::new(selector)),attack:None,pre_delay:Fp::ZERO,melee:None,on_cast_end:vec![]}),..Default::default()};
        t.skill=Some(skill_def(sid,lv,plan,Fp::ZERO)?);t.skill_switch=None;
        t.refusals.retain(|(m,_)|*m!=Mech::SkillCastOther);
        return Ok(());
    }
    for c in &p.comps {
        if !matches!(c.class.as_str(), "CastSkill" | "AnimatedActionToTargetAbility" | "AdvancedSelector" | "AutoLoadBoxRange" | "AlwaysTrigger" | "BuffAfterAffecting" | "PhysicsRange" | "SelectorTrigger")
            && !crate::component::is_presentation(&c.class)
        {
            return Err(format!("{sid}: unsupported token skill component {}", c.class));
        }
    }
    // CastSkill fields: the read subset and the explicit values of the rest.
    validate_token_cast(sid, cast)?;
    // Ability fields: target-cast shape only.
    if ability.actions.as_ref().is_some_and(|a| !a.is_null() && a.as_array().is_none_or(|x| !x.is_empty())) {
        return Err(format!("{sid}: AnimatedActionToTargetAbility _actions"));
    }
    let active = ability.buffs.get("_activeBuffs").cloned().unwrap_or_default();
    if active.is_empty() {
        return Err(format!("{sid}: AnimatedActionToTargetAbility without _activeBuffs"));
    }
    for (k, v) in &ability.opts {
        let ok = match k.as_str() {
            "_selector" => v.get("$ref").is_some(),
            "_selectTargetSource" => v.as_i64() == Some(1),
            "_selectTargetTiming" => matches!(v.as_i64(),Some(0|1)),
            // [STUB AnimatedActionToTargetAbility] Literal effects resolve at the existing spell point; animation attack events do not alter their payload.
            "_waitForAttackEvent" => matches!(v.as_i64(),Some(0|1)),
            "_timeMode" => v.as_i64() == Some(2),
            "_allowNoTarget" => v.as_i64() == Some(1),
            "_alwaysIncludeTarget" | "_checkFaceToFirstCastTargetDownAttack" | "_forceAsDmgOrHealAbility"
            | "_forceFaceToDirection" | "_faceToDefault" | "_faceToFirstCastTarget" | "_faceToFront"
            | "_useDynamicAttackType" | "_ignoreIfOwnerDead" | "_interuptIfTargetDead"
            | "_ignorePalsyInterrupt" | "_interruptAbilityOnDetach" | "_affectedBySlowDown" | "_onlyPlayEndAnimWhenIsLastAbility" => v.as_i64() == Some(0),
            "_attachPassiveBuffsOnDummy" | "_faceToTarget" | "_attackType" | "_resetCdStrategy" => v.as_i64().is_some(),
            "_cooldown" => v.as_f64().is_some_and(|x| x >= 0.0),
            "_cooldownKey" => v.as_str().is_some(),
            "_preDelay" => v.as_f64().is_some_and(|x| x >= 0.0),
            "_maxAnimScale" | "_escapeTime" => v.as_f64().is_some(),
            "_animKey" | "_downAnimKey" | "_downEndAnimKey" | "_endAnimKey" | "_upAnimKey" | "_upEndAnimKey" => v.as_str().is_some(),
            _ => false,
        };
        if !ok {
            return Err(format!("{sid}: AnimatedActionToTargetAbility {k}={v}"));
        }
    }
    if ability.opts.get("_cooldownKey").and_then(Value::as_str) != Some("duration") {
        return Err(format!("{sid}: AnimatedActionToTargetAbility cooldown key not duration"));
    }
    let bb = crate::skill::blackboard(&lv["blackboard"]);
    let get = |k: &str| bb.get(&k.to_ascii_lowercase()).copied();
    // AbilityStandard.CastToTarget/UpdateTargets source 1: the owner.
    let selector = crate::selector_runtime::compile_selector(&p, ability, &get).map_err(|e| format!("{sid}: selector {e}"))?;
    let spath = ability.opts.get("_selector").and_then(|v| v.get("$ref")).and_then(Value::as_str).and_then(|r| r.split_once('#')).map(|x| x.0).ok_or("selector ref")?;
    let sel = p.at(spath).find(|c| c.class == "AdvancedSelector").ok_or("selector object")?;
    if sel.opt_i64("_abnormalFlag") != 46 || sel.opt_i64("_excludeAbnormalFlag") != 46 {
        return Err(format!("{sid}: selector abnormal flag filter (only E_NUM 46 is unread/inert)"));
    }
    let mut buffs = Vec::new();
    for b in &active {
        if let Some(cb) = crate::component::bind_buff(b, &get, false, true).map_err(|e| format!("{sid}: active buff {e}"))? {
            buffs.push(cb);
        }
    }
    if buffs.is_empty() {
        return Err(format!("{sid}: _activeBuffs have no effect"));
    }
    let duration = Fp::from_data(lv["duration"].as_f64().ok_or("skill duration")?);
    let pre_delay = Fp::from_data(ability.opt_f64("_preDelay").max(0.0));
    let min_targets=if let Some(trigger)=p.comps.iter().find(|c|c.class=="SelectorTrigger"){
        if trigger.opt_i64("_keepTarget")!=0 || trigger.opt_i64("_overrideSearchTargetTick")!=-1 || trigger.opt_i64("_minTargetNum")<0 {return Err("SelectorTrigger options unsupported".into());}
        trigger.opt_i64("_minTargetNum") as usize
    }else{0};
    let mut after=Vec::new();for c in p.comps.iter().filter(|c|c.class=="BuffAfterAffecting"){
        if c.opt_i64("_onlyCheckOnStopAffect")!=0{return Err("BuffAfterAffecting stop-only branch unsupported".into());}
        for b in c.buffs.get("_buffs").into_iter().flatten(){if let Some(cb)=crate::component::bind_buff(b,&get,false,true)?{after.push(cb);}}
    }
    let plan = crate::opskill::SkillPlan {
        buffs,after,
        cast: Some(crate::opskill::TokenCast {min_targets, selector: Some(Arc::new(selector)), attack: None, pre_delay, melee: None, on_cast_end: Vec::new() }),
        infinite: duration <= Fp::ZERO,
        switch_state: cast.opt_i64("_switchToState") != 0,
        ..Default::default()
    };
    let (text, _, missing) = crate::skill::render(lv["description"].as_str().unwrap_or(""), &bb);
    let sp = &lv["spData"];
    let skill_type = match lv["skillType"].as_i64() {
        Some(1) => crate::skill::SkillType::Manual,
        Some(2) => crate::skill::SkillType::Auto,
        n => return Err(format!("{sid}: skillType {n:?}")),
    };
    t.skill = Some(crate::skill::SkillDef {
        original_blackboard: bb,
        native_blackboard: crate::active_buff_lifetime::initialized_skill_board(lv),
        skill_id: sid.to_string(),
        prefab_id: Some(crate::skill::level_prefab_id(lv)?.ok_or("valid skill has no prefabId")?.to_string()),
        skill_type,
        duration_type: 0,
        duration,
        sp_type: sp["spType"].as_i64().ok_or("skill spType")?,
        sp_cost: Fp::from_data(sp["spCost"].as_f64().ok_or("skill spCost")?),
        init_sp: Fp::from_data(sp["initSp"].as_f64().ok_or("skill initSp")?),
        increment: Fp::from_data(sp["increment"].as_f64().ok_or("skill increment")?),
        max_charge: sp["maxChargeTime"].as_u64().unwrap_or(1).max(1) as u32,
        family: crate::skill::Family::Prefab { switch: false },
        text,
        text_unresolved: missing,
        range_id: lv["rangeId"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
        hit_cc: Default::default(),
        prefab: Some(Arc::new(plan)),
        refusal: None,
    });
    t.skill_switch = None;
    t.refusals.retain(|(m, _)| *m != Mech::SkillCastOther);
    Ok(())
}

/// T09a: a predefined token's `CastSkill` + `RangedAttack` skill
/// (sktok_ballis). RangedAttack `_selectTargetSource` 2 / no selector and
/// `_allowNoTarget` 1: CastSkill.DoCast -> AbilityStandard.
/// CastDirectly; RangedAttack.DoCastOnTargets emits a
/// projectile to the input position even when the target is invalid
/// (`_emitToInputPosWhenTargetIsInvalid` 1). `projectile_ballis` has
/// SimpleProjectile + FarthestPointMovement + HitBehaviour (`on_reach` false):
/// the projectile sweeps forward and hits the first target within radius.
fn compile_token_line_skill(sid: &str, lv: &Value, t: &mut OperatorTemplate, skill_raw: &Value) -> Result<(), String> {
    let p = crate::predefined_assets::prefab(skill_raw);
    let cast = p.comps.iter().find(|c| c.class == "CastSkill").ok_or_else(|| format!("{sid}: no CastSkill"))?;
    let ability = p.comps.iter().find(|c| c.class == "RangedAttack").ok_or_else(|| format!("{sid}: no RangedAttack"))?;
    for c in &p.comps {
        if !matches!(c.class.as_str(), "CastSkill" | "RangedAttack" | "AlwaysTrigger") && !crate::component::is_presentation(&c.class) {
            return Err(format!("{sid}: unsupported token skill component {}", c.class));
        }
    }
    validate_token_cast(sid, cast)?;
    const RANGED_READ: &[&str] = &[
        "_activeBuffs", "_affectedBySlowDown", "_allowNoTarget", "_alwaysIncludeTarget", "_animKey", "_atkScale", "_atkScaleKey",
        "_attachPassiveBuffsOnDummy", "_attackType", "_checkFaceToFirstCastTargetDownAttack", "_cooldown", "_cooldownKey",
        "_damageType", "_deliveryParaWhenReplaceActionNode", "_downAnimKey", "_downEndAnimKey", "_elementDamageType",
        "_emitToInputPosWhenTargetIsInvalid", "_emitToInputRootTileWhenTargetIsInvalid", "_endAnimKey", "_epDamageRatio",
        "_escapeTime", "_extraDamageType", "_extraProjectileKeys", "_faceToDefault", "_faceToFirstCastTarget", "_faceToFront",
        "_faceToTarget", "_fireAttackFinishWhenProjectileInvalid", "_fireCreateProjectileEvent", "_forceAsDmgOrHealAbility",
        "_forceFaceToDirection", "_ignoreIfOwnerDead", "_ignorePalsyInterrupt", "_interruptAbilityOnDetach", "_interuptIfTargetDead",
        "_maxAnimScale", "_minPostDelayWhenProjectileInvalid", "_mountGroup", "_mountPointType", "_notClearProjectileWhenCastEnd",
        "_onlyPlayEndAnimWhenIsLastAbility", "_preDelay", "_projectileDestination", "_projectileKey", "_resetCdStrategy",
        "_selectTargetSource", "_selectTargetTiming", "_selector", "_timeMode", "_transferSource", "_upAnimKey", "_upEndAnimKey",
        "_useCachedAtkOnly", "_useDynamicAttackType", "_useMountGroup", "_waitForAnimEndWhenProjectileInvalid",
        "_waitForAttackEvent", "_waitForProjectileInvalid",
    ];
    for k in ability.opts.keys() {
        if !RANGED_READ.contains(&k.as_str()) {
            return Err(format!("{sid}: RangedAttack {k}"));
        }
    }
    fn int(a: &crate::prefab::Comp, k: &str) -> i64 {
        a.opts.get(k).and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))).unwrap_or(0)
    }
    let ok = ability.opts.get("_selector").is_none_or(Value::is_null)
        && int(ability, "_selectTargetSource") == 2
        && int(ability, "_selectTargetTiming") == 0
        && int(ability, "_allowNoTarget") == 1
        && int(ability, "_alwaysIncludeTarget") == 1
        && int(ability, "_timeMode") == 0
        && int(ability, "_useCachedAtkOnly") == 0
        && int(ability, "_useDynamicAttackType") == 0
        && int(ability, "_transferSource") == 0
        && int(ability, "_waitForProjectileInvalid") == 0
        && int(ability, "_notClearProjectileWhenCastEnd") == 0
        && int(ability, "_fireCreateProjectileEvent") == 0
        && int(ability, "_fireAttackFinishWhenProjectileInvalid") == 0
        && int(ability, "_emitToInputPosWhenTargetIsInvalid") == 1
        && int(ability, "_emitToInputRootTileWhenTargetIsInvalid") == 0
        && int(ability, "_useMountGroup") == 0
        && int(ability, "_elementDamageType") == 0
        && int(ability, "_extraDamageType") == 0
        && ability.opts.get("_epDamageRatio").and_then(Value::as_f64).unwrap_or(0.0) == 0.0
        && ability.buffs.get("_activeBuffs").is_none_or(|v| v.is_empty())
        && ability.opts.get("_extraProjectileKeys").is_none_or(|v| v.as_array().is_none_or(|a| a.is_empty()))
        && ability.opts.get("_cooldownKey").and_then(Value::as_str) == Some("duration")
        && ability.opts.get("_projectileKey").and_then(Value::as_str).is_some_and(|s| !s.is_empty());
    if !ok {
        return Err(format!("{sid}: RangedAttack option outside the read no-target line rules"));
    }
    let key = ability.opt_str("_projectileKey").to_string();
    let prefab = crate::prefab::get().projectiles.get(&key).ok_or_else(|| format!("{sid}: projectile {key} missing"))?;
    let speed = prefab.speed.filter(|v| *v > 0.0).ok_or_else(|| format!("{sid}: projectile {key} speed"))?;
    let radius = prefab.radius.filter(|v| *v > 0.0).ok_or_else(|| format!("{sid}: projectile {key} radius"))?;
    let hit = prefab.hit.as_ref().ok_or_else(|| format!("{sid}: projectile {key} hit missing"))?;
    if hit.on_reach || !hit.other.is_empty() || !matches!(hit.side, 1 | 2) || hit.category != 1 || hit.motion != 3 {
        return Err(format!("{sid}: projectile {key} hit options"));
    }
    let bb = crate::skill::blackboard(&lv["blackboard"]);
    let scale_key = ability.opt_str("_atkScaleKey");
    if scale_key != "atk_scale" {
        return Err(format!("{sid}: RangedAttack _atkScaleKey {scale_key}"));
    }
    let scale = Fp::from_data(bb.get(scale_key).copied().unwrap_or_else(|| ability.opt_f64("_atkScale")));
    let dtype = match ability.opt_i64("_damageType") {
        1 => crate::data::DamageType::Physical,
        2 => crate::data::DamageType::Magical,
        3 => crate::data::DamageType::True,
        n => return Err(format!("{sid}: RangedAttack _damageType {n}")),
    };
    let duration = Fp::from_data(lv["duration"].as_f64().ok_or("skill duration")?);
    let pre_delay = Fp::from_data(ability.opt_f64("_preDelay").max(0.0));
    let plan = crate::opskill::SkillPlan {
        cast: Some(crate::opskill::TokenCast {min_targets:0,
            selector: None,
            attack: Some(crate::opskill::TokenAttack {
                projectile: key,
                speed: Fp::from_data(speed),
                radius: Fp::from_data(radius),
                atk_scale: scale,
                dtype,
                side: hit.side,
                category: hit.category,
                motion: hit.motion,
            }),
            pre_delay,
            melee: None,
            on_cast_end: Vec::new(),
        }),
        infinite: duration <= Fp::ZERO,
        switch_state: cast.opt_i64("_switchToState") != 0,
        ..Default::default()
    };
    let (text, _, missing) = crate::skill::render(lv["description"].as_str().unwrap_or(""), &bb);
    let sp = &lv["spData"];
    t.skill = Some(crate::skill::SkillDef {
        original_blackboard: bb,
        native_blackboard: crate::active_buff_lifetime::initialized_skill_board(lv),
        skill_id: sid.to_string(),
        prefab_id: Some(crate::skill::level_prefab_id(lv)?.ok_or("valid skill has no prefabId")?.to_string()),
        skill_type: crate::skill::SkillType::Auto,
        duration_type: 0,
        duration,
        sp_type: sp["spType"].as_i64().ok_or("skill spType")?,
        sp_cost: Fp::from_data(sp["spCost"].as_f64().ok_or("skill spCost")?),
        init_sp: Fp::from_data(sp["initSp"].as_f64().ok_or("skill initSp")?),
        increment: Fp::from_data(sp["increment"].as_f64().ok_or("skill increment")?),
        max_charge: sp["maxChargeTime"].as_u64().unwrap_or(1).max(1) as u32,
        family: crate::skill::Family::Prefab { switch: false },
        text,
        text_unresolved: missing,
        range_id: None,
        hit_cc: Default::default(),
        prefab: Some(Arc::new(plan)),
        refusal: None,
    });
    t.skill_switch = None;
    t.refusals.retain(|(m, _)| *m != Mech::SkillCastOther);
    Ok(())
}

/// T10a: a predefined token's `CastSkillWithCost` + `MeleeAttack` skill
/// (sktok_emp). CastSkillWithCost.DoCast / CastSkill.DoCast
///  -> AbilityStandard.CastToTarget (source 1 = owner)
/// -> `_DoCast` waits `_preDelay` -> DoCastOnTargets (MeleeAttack
/// inherits it, virtual hook) -> per target OnCastOnTarget adds
/// `_activeBuffs` (source owner, ability blackboard) and then
/// DoApplyActionsOnTarget runs the ability's action nodes -- the
/// damage node `AbstractBasicAttack.CreateAndReplaceDamageNode `
/// (owner atk x `_atkScale`, `_damageType`). `ActionToOwner` (a
/// `AbilityStandard.Behaviour`) OnEvent with `_runActionOnEvent` 3
/// (ON_CAST_END) runs `_actions` once (`_onlyRunOnce`) through `_RunActions`
///  with source = target = owner. `ThreePartOneshotAnimation` is
/// the cast's animation behaviour (its fields are animation keys only; M1
/// runs no skill animation, T10b owns that host) 假设：.
fn compile_token_melee_skill(sid: &str, lv: &Value, t: &mut OperatorTemplate, skill_raw: &Value) -> Result<(), String> {
    let p = crate::predefined_assets::prefab(skill_raw);
    let cast = p.comps.iter().find(|c| c.class == "CastSkillWithCost").ok_or_else(|| format!("{sid}: no CastSkillWithCost"))?;
    let ability = p.comps.iter().find(|c| c.class == "MeleeAttack").ok_or_else(|| format!("{sid}: no MeleeAttack"))?;
    let act = p.comps.iter().find(|c| c.class == "ActionToOwner").ok_or_else(|| format!("{sid}: no ActionToOwner"))?;
    for c in &p.comps {
        if !matches!(c.class.as_str(), "CastSkillWithCost" | "MeleeAttack" | "ActionToOwner" | "AdvancedSelector" | "AutoLoadBoxRange" | "ThreePartOneshotAnimation")
            && !crate::component::is_presentation(&c.class)
        {
            return Err(format!("{sid}: unsupported token melee skill component {}", c.class));
        }
    }
    validate_token_cast(sid, cast)?;
    // CastSkillWithCost fields outside the shared CastSkill read set.
    for k in ["_allowSpRecoveryWhenAffecting", "_limitGlobalTriggerTime"] {
        if cast.opt_i64(k) != 0 {
            return Err(format!("{sid}: CastSkillWithCost {k}"));
        }
    }
    if cast.opt_str("_rangeIdUsageType") != "7" && !cast.opts.contains_key("_rangeIdUsageType") {
        return Err(format!("{sid}: CastSkillWithCost _rangeIdUsageType"));
    }
    // MeleeAttack: the shipped attack shape (owner as selector centre, the
    // skill's own range, one attack packet of `_atkScale` x owner atk).
    const MELEE_OK: &[&str] = &[
        "_activeBuffs", "_affectedBySlowDown", "_allowNoTarget", "_alwaysIncludeTarget", "_alwaysPutIncludeTargetFirst",
        "_animKey", "_atkScale", "_atkScaleKey", "_attachPassiveBuffsOnDummy", "_attackType",
        "_checkFaceToFirstCastTargetDownAttack", "_cooldown", "_cooldownKey", "_damageType",
        "_deliveryParaWhenReplaceActionNode", "_downAnimKey", "_downEndAnimKey", "_elementDamageType", "_endAnimKey",
        "_epDamageRatio", "_escapeTime", "_extraDamageType", "_faceToDefault", "_faceToFirstCastTarget", "_faceToFront",
        "_faceToTarget", "_forceAsDmgOrHealAbility", "_forceFaceToDirection", "_ignoreIfOwnerDead", "_ignorePalsyInterrupt",
        "_interruptAbilityOnDetach", "_interuptIfTargetDead", "_maxAnimScale", "_metadata",
        "_onlyPlayEndAnimWhenIsLastAbility", "_preDelay", "_resetCdStrategy", "_selectTargetSource",
        "_selectTargetTiming", "_selector", "_timeMode", "_upAnimKey", "_upEndAnimKey", "_useDynamicAttackType",
        "_waitForAttackEvent", "m_Enabled",
    ];
    for k in ability.opts.keys() {
        if !MELEE_OK.contains(&k.as_str()) {
            return Err(format!("{sid}: MeleeAttack {k}"));
        }
    }
    if ability.opts.get("_selector").and_then(|v| v.get("$ref")).is_none() {
        return Err(format!("{sid}: MeleeAttack without _selector"));
    }
    for k in ["_affectedBySlowDown", "_alwaysIncludeTarget", "_alwaysPutIncludeTargetFirst", "_checkFaceToFirstCastTargetDownAttack",
              "_deliveryParaWhenReplaceActionNode", "_elementDamageType", "_extraDamageType", "_faceToDefault",
              "_faceToFirstCastTarget", "_faceToFront", "_faceToTarget", "_forceAsDmgOrHealAbility", "_forceFaceToDirection",
              "_ignoreIfOwnerDead", "_ignorePalsyInterrupt", "_interruptAbilityOnDetach", "_interuptIfTargetDead",
              "_onlyPlayEndAnimWhenIsLastAbility", "_useDynamicAttackType", "_waitForAttackEvent"] {
        if ability.opt_i64(k) != 0 {
            return Err(format!("{sid}: MeleeAttack {k}"));
        }
    }
    if ability.opt_i64("_selectTargetSource") != 1 || !matches!(ability.opt_i64("_selectTargetTiming"), 0 | 1) {
        return Err(format!("{sid}: MeleeAttack target source/timing"));
    }
    if ability.opt_i64("_attackType") != 1 || ability.opt_i64("_timeMode") != 2 || ability.opt_str("_cooldownKey") != "duration" {
        return Err(format!("{sid}: MeleeAttack attack type / time mode / cooldown key"));
    }
    let raw_comps = skill_raw["components"].as_array().ok_or_else(|| format!("{sid}: components"))?;
    let raw_of = |cls: &str| raw_comps.iter().find(|c| c["class"] == cls);
    // `_metadata` is not a Comp field (prefab.rs comp_of reads only
    // namedAsAlias from it): the blackboard prefix stays raw.
    if raw_of("MeleeAttack").map(|c| c["fields"]["_metadata"]["blackboardPrefix"].as_str().unwrap_or("").to_string()).unwrap_or_default() != "" {
        return Err(format!("{sid}: MeleeAttack blackboard prefix"));
    }
    // ThreePartOneshotAnimation: the ability's animation behaviour. Only the
    // animation fields are read; anything that would change playback state
    // (a down bundle / face override) refuses. M1 runs no skill animation
    // (T10b owns that host) 假设：.
    if let Some(tp) = raw_of("ThreePartOneshotAnimation") {
        let f = &tp["fields"];
        for k in ["_overrideDownAnimation", "_faceToTarget", "_onlyPlayBeginAnimWhenFirstAttack", "_fixAnimWhenCooldownSlow"] {
            if f[k].as_i64().unwrap_or(0) != 0 {
                return Err(format!("{sid}: ThreePartOneshotAnimation {k}"));
            }
        }
        if f["_down"].as_object().is_some_and(|o| o.values().any(|v| v.as_str().is_some_and(|s| !s.is_empty()))) {
            return Err(format!("{sid}: ThreePartOneshotAnimation _down bundle"));
        }
    }
    if ability.opt_f64("_epDamageRatio") != 0.0 || ability.opt_f64("_escapeTime") != 0.0 || ability.opt_f64("_preDelay") < 0.0 {
        return Err(format!("{sid}: MeleeAttack ep / escape / pre-delay"));
    }
    let scale_key = ability.opt_str("_atkScaleKey");
    if scale_key != "atk_scale" {
        return Err(format!("{sid}: MeleeAttack _atkScaleKey {scale_key}"));
    }
    let bb = crate::skill::blackboard(&lv["blackboard"]);
    let get = |k: &str| bb.get(&k.to_ascii_lowercase()).copied();
    let scale = Fp::from_data(get(scale_key).unwrap_or_else(|| ability.opt_f64("_atkScale")));
    if scale <= Fp::ZERO {
        return Err(format!("{sid}: MeleeAttack nonpositive _atkScale"));
    }
    let dtype = match ability.opt_i64("_damageType") {
        1 => crate::data::DamageType::Physical,
        2 => crate::data::DamageType::Magical,
        3 => crate::data::DamageType::True,
        n => return Err(format!("{sid}: MeleeAttack _damageType {n}")),
    };
    // The selector's AdvancedSelector fields M1 already translates; its
    // `_abnormalFlag` / `_excludeAbnormalFlag` ctor default 46 = E_NUM means
    // "no filter" (T09a, no reader in the class).
    let selector = crate::selector_runtime::compile_selector(&p, ability, &get).map_err(|e| format!("{sid}: melee selector {e}"))?;
    let spath = ability.opts.get("_selector").and_then(|v| v.get("$ref")).and_then(Value::as_str).and_then(|r| r.split_once('#')).map(|x| x.0).ok_or("selector ref")?;
    let sel = p.at(spath).find(|c| c.class == "AdvancedSelector").ok_or("selector object")?;
    if sel.opt_i64("_abnormalFlag") != 46 || sel.opt_i64("_excludeAbnormalFlag") != 46 {
        return Err(format!("{sid}: melee selector abnormal flag filter"));
    }
    // ActionToOwner: ON_CAST_END (3), once, actions through the node compiler.
    if act.opt_i64("_runActionOnEvent") != 3 || act.opt_i64("_onlyRunOnce") != 1 {
        return Err(format!("{sid}: ActionToOwner event / onlyRunOnce"));
    }
    let raw_actions = raw_of("ActionToOwner").and_then(|c| c["fields"]["_actions"]["SerializedState"].as_str())
        .ok_or_else(|| format!("{sid}: ActionToOwner _actions"))?;
    let list: Vec<Value> = serde_json::from_str(raw_actions).map_err(|e| format!("{sid}: ActionToOwner _actions {e}"))?;
    if list.is_empty() {
        return Err(format!("{sid}: ActionToOwner empty _actions"));
    }
    let body = json!({"eventToActions": {"ON_BUFF_START": list}});
    let g = crate::nodes::compile("action_to_owner", &body, &get, &|_| None).map_err(|e| format!("{sid}: ActionToOwner {e}"))?;
    let on_cast_end = g.ops(crate::nodes::Ev::BuffStart).map(<[crate::nodes::Op]>::to_vec).unwrap_or_default();
    if on_cast_end.is_empty() {
        return Err(format!("{sid}: ActionToOwner actions compiled to nothing"));
    }
    let active = ability.buffs.get("_activeBuffs").cloned().unwrap_or_default();
    if active.is_empty() {
        return Err(format!("{sid}: MeleeAttack without _activeBuffs"));
    }
    let mut buffs = Vec::new();
    for b in &active {
        if let Some(cb) = crate::component::bind_buff(b, &get, false, true).map_err(|e| format!("{sid}: active buff {e}"))? {
            buffs.push(cb);
        }
    }
    if buffs.is_empty() {
        return Err(format!("{sid}: _activeBuffs have no effect"));
    }
    let duration = Fp::from_data(lv["duration"].as_f64().ok_or("skill duration")?);
    let pre_delay = Fp::from_data(ability.opt_f64("_preDelay").max(0.0));
    let min_targets=if let Some(trigger)=p.comps.iter().find(|c|c.class=="SelectorTrigger"){
        if trigger.opt_i64("_keepTarget")!=0 || trigger.opt_i64("_overrideSearchTargetTick")!=-1 || trigger.opt_i64("_minTargetNum")<0 {return Err("SelectorTrigger options unsupported".into());}
        trigger.opt_i64("_minTargetNum") as usize
    }else{0};
    let mut after=Vec::new();for c in p.comps.iter().filter(|c|c.class=="BuffAfterAffecting"){
        if c.opt_i64("_onlyCheckOnStopAffect")!=0{return Err("BuffAfterAffecting stop-only branch unsupported".into());}
        for b in c.buffs.get("_buffs").into_iter().flatten(){if let Some(cb)=crate::component::bind_buff(b,&get,false,true)?{after.push(cb);}}
    }
    let plan = crate::opskill::SkillPlan {
        buffs,after,
        cast: Some(crate::opskill::TokenCast {min_targets:0,
            selector: Some(Arc::new(selector)),
            attack: None,
            pre_delay,
            melee: Some(crate::opskill::TokenMelee { atk_scale: scale, dtype }),
            on_cast_end,
        }),
        infinite: duration <= Fp::ZERO,
        switch_state: cast.opt_i64("_switchToState") != 0,
        ..Default::default()
    };
    let (text, _, missing) = crate::skill::render(lv["description"].as_str().unwrap_or(""), &bb);
    let sp = &lv["spData"];
    let skill_type = match lv["skillType"].as_i64() {
        Some(1) => crate::skill::SkillType::Manual,
        Some(2) => crate::skill::SkillType::Auto,
        n => return Err(format!("{sid}: skillType {n:?}")),
    };
    t.skill = Some(crate::skill::SkillDef {
        original_blackboard: bb,
        native_blackboard: crate::active_buff_lifetime::initialized_skill_board(lv),
        skill_id: sid.to_string(),
        prefab_id: Some(crate::skill::level_prefab_id(lv)?.ok_or("valid skill has no prefabId")?.to_string()),
        skill_type,
        duration_type: 0,
        duration,
        sp_type: sp["spType"].as_i64().ok_or("skill spType")?,
        sp_cost: Fp::from_data(sp["spCost"].as_f64().ok_or("skill spCost")?),
        init_sp: Fp::from_data(sp["initSp"].as_f64().ok_or("skill initSp")?),
        increment: Fp::from_data(sp["increment"].as_f64().ok_or("skill increment")?),
        max_charge: sp["maxChargeTime"].as_u64().unwrap_or(1).max(1) as u32,
        family: crate::skill::Family::Prefab { switch: false },
        text,
        text_unresolved: missing,
        range_id: lv["rangeId"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
        hit_cc: Default::default(),
        prefab: Some(Arc::new(plan)),
        refusal: None,
    });
    t.skill_switch = None;
    t.refusals.retain(|(m, _)| *m != Mech::SkillCastOther);
    Ok(())
}

/// Review round 5: the operator route of the wrapped-skill compile. An
/// operator skill prefab whose CastSkill casts a root `ActiveAbilityWrapper`
/// (data/operator_wrapped_skills.json) runs the same host as a predefined
/// token's: CastSkill.DoCast casts the wrapper,
/// ActiveAbilityWrapper.DoSetData gives every `_wrappedAbilities`
/// entry the wrapper's data, OnSpellStart attaches them
/// (`Ability.Attach`) and sets m_lifeTime = _GetLifeTime
/// (`_isInfinity` -> FP.MaxValue, else bb[`_durationKey`]), OnCastEnd
///  / StopAffect detach them. `lv` is the selected,
/// rune-preprocessed level. Character._PreprocessSkill writes the
/// level duration into the blackboard as `duration` before the factory
/// (InitIfNot; same write as the predefined path, 假设：
/// for the literal name). The CastSkill fields follow the operator
/// CastSkill rules of opskill.rs (`operator_cast_check`), not the token
/// container whitelist; a non-zero durationType (ammo / special duration
/// controllers) refuses. Every object the wrapper does not own still
/// refuses the whole skill (`unowned ability`).
pub(crate) fn compile_operator_wrapped_skill(sid: &str, lv: &Value, t: &mut OperatorTemplate, raw: &Value) -> Result<(), String> {
    if lv["durationType"].as_i64() != Some(0) { return Err(format!("{sid}: durationType {}", lv["durationType"])); }
    let passive = lv["skillType"].as_i64() == Some(0) || lv["spData"]["spType"].as_i64() == Some(8);
    if passive { return Err(format!("{sid}: passive skill")); }
    let duration = lv["duration"].as_f64().ok_or("skill duration")?;
    let initialized = if duration >= 0.0 {
        override_skill_blackboard(lv, &json!([{"key":"duration","value":duration,"valueStr":null}]))?
    } else { lv.clone() };
    let _strings = crate::component::AbilityBbStr::set(initialized["blackboard"].as_array().into_iter().flatten().filter_map(|b| {
        Some((b["key"].as_str()?.to_ascii_lowercase(), b["valueStr"].as_str()?.to_string()))
    }).collect());
    let prefab_id = crate::skill::level_prefab_id(&initialized)?.ok_or("valid skill has no prefabId")?.to_string();
    compile_wrapped_skill(sid, &initialized, t, raw, true)?;
    // BasicSkill._allowSpRecoveryWhenAffecting: the explicit asset field
    // (opskill::sp_recovery_asset, getters /).
    let recover = crate::opskill::sp_recovery_asset(&prefab_id);
    if recover.is_none() {
        return Err(format!("missing BasicSkill SP recovery asset: {prefab_id}"));
    }
    if let Some(def) = t.skill.as_mut() {
        if let Some(plan) = def.prefab.as_mut() {
            std::sync::Arc::make_mut(plan).recover_sp_when_affecting = recover;
        }
    }
    Ok(())
}

fn compile_wrapped_skill(sid: &str, lv: &Value, t: &mut OperatorTemplate, raw: &Value, operator: bool) -> Result<(), String> {    reject_skill_prefix(sid, raw)?;
    let p = crate::predefined_assets::prefab(raw);
    let cast = p.comps.iter().find(|c| c.class == "CastSkill").ok_or_else(|| format!("{sid}: wrapper without CastSkill"))?;
    if operator {
        crate::opskill::operator_cast_check(cast, lv).map_err(|e| format!("{sid}: {e}"))?;
    } else {
        validate_container(sid, cast, false)?;
    }
    let wrapper = p.comps.iter().find(|c| c.class == "ActiveAbilityWrapper" && c.path == cast.path).ok_or_else(|| format!("{sid}: no root ActiveAbilityWrapper"))?;
    for k in wrapper.opts.keys() {
        // T11b: `_preDelay` (EasyToStartAbility's wait before OnSpellStart) and
        // a null `_selector` (the wrapper casts nothing of its own) are read
        // below; every other field keeps the T10b whitelist.
        if !matches!(k.as_str(), "_wrappedAbilities" | "_isInfinity" | "_durationKey" | "_attachPassiveBuffsOnDummy" | "_resetCdStrategy" | "_preDelay" | "_selector") {
            return Err(format!("{sid}: ActiveAbilityWrapper {k}"));
        }
    }
    if wrapper.opts.get("_selector").is_some_and(|v| !v.is_null()) {
        return Err(format!("{sid}: ActiveAbilityWrapper _selector"));
    }
    if !wrapper.buffs.is_empty() || !wrapper.nodes.is_empty() { return Err(format!("{sid}: wrapper actions/buffs")); }
    let bb = crate::skill::blackboard(&lv["blackboard"]);
    let duration_key = wrapper.opts.get("_durationKey").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("duration").to_ascii_lowercase();
    let duration = Fp::from_data(bb.get(&duration_key).copied().unwrap_or(0.0));
    let infinite = wrapper.opt_i64("_isInfinity") != 0;
    if !infinite && duration <= Fp::ZERO { return Err(format!("{sid}: zero-duration wrapper lifetime")); }
    let pre = wrapper.opt_f64("_preDelay");
    if !pre.is_finite() || pre < 0.0 { return Err(format!("{sid}: ActiveAbilityWrapper _preDelay {pre}")); }
    {}
    // Review round 5: the keys the bound objects read (the operator route
    // refuses a level blackboard key no object reads, as opskill.rs does).
    let reads = std::cell::RefCell::new(BTreeSet::new());
    reads.borrow_mut().insert(duration_key.clone());
    if bb.contains_key("skill_max_trigger_time") { reads.borrow_mut().insert("skill_max_trigger_time".into()); }
    let read = |k: &str| { let k = k.to_ascii_lowercase(); let v = bb.get(&k).copied(); reads.borrow_mut().insert(k); v };
    let refs = wrapper.opts.get("_wrappedAbilities").and_then(Value::as_array).ok_or("wrapper member refs")?;
    let mut members = Vec::new();
    for r in refs {
        let r = r["$ref"].as_str().ok_or("wrapper member reference")?;
        let (path, class) = r.split_once('#').ok_or("wrapper member identity")?;
        let a = p.comps.iter().find(|c| c.path == path && c.class == class).ok_or_else(|| format!("{sid}: wrapper member {r} missing"))?;
        members.push(crate::component::bind_predefined_skill_ability(&p, a, &read)?);
    }
    if members.is_empty() { return Err(format!("{sid}: wrapper without members")); }
    for c in p.comps.iter().filter(|c| c.kind == "ability") {
        if c.path == wrapper.path && c.class == wrapper.class { continue; }
        if !members.iter().any(|a| a.path == c.path && a.class == c.class) { return Err(format!("{sid}: unowned ability {}:{}", c.path, c.class)); }
    }
    // T11b: the wrapper object's own behaviours. `BuffToOwnerDuringAbility`
    // (OnEvent ) is the ON_SPELL_ON consumer of this ability; any
    // other behaviour at that path would need its own host and refuses.
    let get = |k: &str| read(k);
    let mut skill_start=Vec::new();
    let mut during = Vec::new();
    for c in p.comps.iter().filter(|c| c.path == wrapper.path && c.class != wrapper.class && c.class != "CastSkill") {
        if c.class == "ThreePartChannelingAnimation" {
            // T11b: the T10b animation-only behaviour, same validation as the
            // enemy/operator prefab compile (`channeling_animation_refusal`).
            if let Some(why) = crate::component::channeling_animation_refusal(c) {
                return Err(format!("{sid}: wrapper behaviour ThreePartChannelingAnimation ({why})"));
            }
            continue;
        }
        if c.class=="BuffDuringSkill" {for b in c.buffs.get("_buffs").into_iter().flatten(){if let Some(cb)=crate::component::bind_buff(b,&get,false,true)?{skill_start.push(cb);}}continue;}
        if c.class != "BuffToOwnerDuringAbility" { return Err(format!("{sid}: wrapper behaviour {}", c.class)); }
        during.push(crate::opskill::bind_during_ability(c, &get).map_err(|e| format!("{sid}: {e}"))?);
    }
    // This path's event2 is emitted in cast_skill's direct wrapper branch.
    // Character SkillState currently bypasses that branch (and its pre-delay);
    // do not admit behaviour event fields without that producer.
    if !during.is_empty() && cast.opt_i64("_switchToState") != 0 {
        return Err(format!("{sid}: BuffToOwnerDuringAbility SkillState event producer missing"));
    }
    if operator {
        // `talent@` keys belong to the `_applyBlackboardBySkill` talent
        // (opskill.rs); `duration` is the preprocessed lifetime key.
        let reads = reads.borrow();
        if let Some(k) = bb.keys().find(|k| !reads.contains(*k) && !k.starts_with("talent@") && k.as_str() != "duration") {
            return Err(format!("{sid}: blackboard {k} read by no wrapped object"));
        }
    }
    let start = t.comp_talents.len();
    let count = members.len();
    t.comp_talents.extend(members);
    let plan = crate::opskill::SkillPlan {
        trigger_limit: crate::opskill::cast_trigger_limit(cast, lv)?,
        wrapped_indices: (start..start + count).collect(), infinite,
        switch_state: cast.opt_i64("_switchToState") != 0,
        during, skill_start, wrapper_pre_delay: Fp::from_data(pre),
        ..Default::default()
    };
    t.skill = Some(skill_def(sid, lv, plan, duration)?);
    t.skill_switch = None;
    t.refusals.retain(|(m, _)| *m != Mech::SkillCastOther);
    Ok(())
}

impl<S: Sink> Battle<S> {
    pub(crate) fn wrapped_comp_active(&self, uid: Uid, i: usize) -> bool {
        let Some(op) = self.world.op[uid as usize].as_ref() else { return true };
        let Some(plan) = self.ops[op.template as usize].skill.as_ref().and_then(|s| s.prefab.as_ref()) else { return true };
        if !plan.wrapped_indices.contains(&i) { return true; }
        op.skill.and_then(|s| s.active).is_some_and(|b| !self.buffs.insts[b as usize].finished)
    }

    pub(crate) fn activate_wrapped_skill(&mut self, uid: Uid) {
        let Some(t) = self.comp_tpl(uid) else { return };
        let Some(op) = self.world.op[uid as usize].as_ref() else { return };
        let indices = self.ops[op.template as usize].skill.as_ref().and_then(|s| s.prefab.as_ref()).map(|p| p.wrapped_indices.clone()).unwrap_or_default();
        for i in indices { self.comp_attach(uid, t, i); }
    }

    pub(crate) fn deactivate_wrapped_skill(&mut self, uid: Uid) {
        let Some(op) = self.world.op[uid as usize].as_ref() else { return };
        let indices = self.ops[op.template as usize].skill.as_ref().and_then(|s| s.prefab.as_ref()).map(|p| p.wrapped_indices.clone()).unwrap_or_default();
        for i in indices { self.comp_detach(uid, i); }
    }

    pub(crate) fn run_trap_op(&mut self, cx: &Ctx, op: &TrapOp) -> bool {
        match *op {
            TrapOp::MaxCost { source, delta, clamp_current } => {
                let source = self.node_role(cx, source);
                if source.is_some_and(|u| self.world.unit_meta[u as usize].player_side > 1) {
                    self.refuse(Mech::PredefinedToken, "ModifyMaxCost non-local player pool".into());
                    return false;
                }
                let pre = self.level.options.max_cost;
                // SetMaxCost:69-93 clamps to MAX_COST_CEIL via
                // MathUtil.Min<int> VA64a58a0; it does not clamp to zero.
                self.level.options.max_cost = (pre as i32).wrapping_add(delta as i32) as i64;
                self.level.options.max_cost = self.level.options.max_cost.min(self.max_cost_ceil);
                let post = self.level.options.max_cost;
                if clamp_current && self.cost > post {
                    let before = self.cost;
                    self.cost = post;
                    self.emit_cost_change(source, "max_cost_clamp", before, post);
                }
                let r = source.map(|u| self.world.uref(u));
                self.emit(Kind::CostChange, r, None, || Payload::Raw {
                    logic: json!({"reason":"modify_max_cost","delta":delta}).as_object().unwrap().clone(),
                    pre: json!({"max_cost":pre}).as_object().unwrap().clone(),
                    post: json!({"max_cost":post}).as_object().unwrap().clone(),
                });
                true
            }
            TrapOp::CharacterLimit { source, delta, side_from_source } => {
                let source = self.node_role(cx, source);
                if side_from_source && source.is_some_and(|u| self.world.unit_meta[u as usize].player_side > 1) {
                    self.refuse(Mech::PredefinedToken, "ModifyCharacterLimit non-player-zero pool".into());
                    return false;
                }
                let pre = self.level.options.character_limit;
                self.level.options.character_limit = (pre + delta).max(0);
                let post = self.level.options.character_limit;
                let r = source.map(|u| self.world.uref(u));
                self.emit(Kind::CostChange, r, None, || Payload::Raw {
                    logic: json!({"reason":"modify_character_limit","delta":delta}).as_object().unwrap().clone(),
                    pre: json!({"character_limit":pre}).as_object().unwrap().clone(),
                    post: json!({"character_limit":post}).as_object().unwrap().clone(),
                });
                true
            }
        }
    }

    /// Called once per Character update slot when it has no attack. This
    /// keeps passive devices' skills and component abilities in the same
    /// BuffStore/Character controller as combat-capable characters.
    pub(crate) fn tick_predefined_character(&mut self, uid: Uid) {
        if self.other_lz_tokens_attack(uid) {return;}
        if self.tv_tokens_token_attack(uid) {return;}
        if self.talent_probability_cost_attack(uid){return;}
        if self.ak_tokens_attack(uid){return;}
        if self.crowd_summons_attack(uid){return;}
        let u = uid as usize;
        if self.world.comp[u].is_some() { self.comp_update(uid); }
        if self.world.op_skill_cast[u].is_some() {
            self.op_skill_step(uid);
            return;
        }
        self.gain_sp(uid, 1);
        self.skill_auto(uid);
        // [STUB Character.OnTick] Predefined characters share the ordinary
        // normal-attack host too; passive devices have no registered attack.
        if self.world.alive[u] && self.world.op_skill_cast[u].is_none() {
            self.global_aura_token_attack(uid);
        }
    }

    /// Cost checking is a separate predicate from SP readiness. The
    /// operation side is playerSide, independent of a trap's enemy Side.
    pub(crate) fn predefined_skill_cost(&self, uid: Uid) -> Option<i64> {
        let op = self.world.op[uid as usize].as_ref()?;
        let t = &self.ops[op.template as usize];
        if !t.predefined { return None; }
        t.skill.as_ref()?.prefab.as_ref()?.required_cost
    }

    pub(crate) fn predefined_skill_cost_ready(&self, uid: Uid) -> bool {
        self.predefined_skill_cost(uid).is_none_or(|cost| self.cost >= cost)
    }

    pub(crate) fn pay_predefined_skill_cost(&mut self, uid: Uid) -> bool {
        let Some(cost) = self.predefined_skill_cost(uid) else { return true };
        if self.cost < cost { return false; }
        let pre = self.cost;
        self.cost -= cost;
        if self.cost != pre { self.emit_cost_change(Some(uid), "cast_skill_with_cost", pre, self.cost); }
        true
    }

    /// Shared Entity HP recovery consumer, not a healing attack (HEAL_FREE
    /// does not suppress it: get_canRecoverHp ).
    pub(crate) fn tick_hp_recovery(&mut self, uid: Uid) {
        if !self.world.alive[uid as usize] { return; }
        let u = uid as usize;
        let rate = self.world.attrs[u].get(Attr::HpRecoveryPerSec)
            + self.world.stats[u].max_hp.mul(self.world.attrs[u].get(Attr::HpRecoveryPerSecByMaxHpRatio));
        if rate <= Fp::from_raw(42_950) { return; }
        // [STUB Entity._UpdateHpRecovery] Recovery amplification is already
        // in the absolute/ratio attribute channels. heal_scale belongs to
        // healing packets; multiplying it here applies the same text twice.
        // 假设： _UpdateHpRecovery is still packed.
        // The caller supplies deltaTime and the exact source getters above
        // supply the rate; integrate the ordinary positive HP delta here.
        let pre = self.world.hp[u];
        let post = (pre + rate.mul(self.dt)).min(self.world.stats[u].max_hp);
        if pre == post { return; }
        self.world.hp[u] = post;
        self.emit_recovery_sources(uid,pre,post);
    }

    /// [STUB Entity._UpdateHpRecovery] Keep the actual Buff source and key.
    /// Attribute factors modify a recovery producer rather than impersonating
    /// its healer. 假设： capping and negative modifiers share the effective
    /// recovery proportionally among its positive producers; totals stay exact.
    fn emit_recovery_sources(&mut self,uid:Uid,pre:Fp,post:Fp) {
        if !S::ENABLED{return;}
        use crate::attributes::FormulaItem as F;
        let entries=self.buffs.owner_mod_entries(uid);
        let mut parts:std::collections::BTreeMap<Option<u32>,Fp>=std::collections::BTreeMap::new();
        for attr in [Attr::HpRecoveryPerSec,Attr::HpRecoveryPerSecByMaxHpRatio] {
            let mut base=vec![(None,self.world.attrs[uid as usize].raw[attr.idx()])];
            let(mut bm,mut bs,mut m,mut s)=(Fp::ZERO,Fp::ONE,Fp::ZERO,Fp::ONE);
            for &(b,a,f,v) in &entries {if a!=attr{continue;}match f {
                F::BaseAddition=>base.push((Some(b),v)),F::BaseMultiplier=>bm+=v,F::BaseFinalScaler=>bs=bs.mul(v),
                F::Multiplier=>m+=v,F::FinalScaler=>s=s.mul(v),_=>{}
            }}
            for (_,v) in &mut base{*v=v.mul((Fp::ONE+bm).max(Fp::ZERO)).mul(bs);}
            for &(b,a,f,v) in &entries {if a==attr&&f==F::Addition{base.push((Some(b),v));}}
            for (_,v) in &mut base{*v=v.mul((Fp::ONE+m).max(Fp::ZERO));}
            for &(b,a,f,v) in &entries {if a==attr&&f==F::FinalAddition{base.push((Some(b),v));}}
            let total=base.iter().fold(Fp::ZERO,|sum,(_,v)|sum+v.mul(s));
            if total<=Fp::ZERO{continue;}
            let clamped=self.world.attrs[uid as usize].get(attr).div(total);
            let channel=if attr==Attr::HpRecoveryPerSecByMaxHpRatio{self.world.stats[uid as usize].max_hp}else{Fp::ONE};
            for (b,v) in base{*parts.entry(b).or_default()+=v.mul(s).mul(clamped).mul(channel);}
        }
        let parts:Vec<_>=parts.into_iter().filter(|(_,v)|*v>Fp::ZERO).collect();
        let total=parts.iter().fold(Fp::ZERO,|sum,(_,v)|sum+*v);
        if total<=Fp::ZERO{return;}
        let modifiers:Vec<_>=entries.iter().filter(|(_,a,_,_)|matches!(a,Attr::HpRecoveryPerSec|Attr::HpRecoveryPerSecByMaxHpRatio)).map(|(b,_,f,v)|json!({"buff":b,"effect":self.buffs.spec_of(*b).key,"source":self.buffs.insts[*b as usize].source,"formula":f.name(),"value":v.to_f64()})).collect();
        let mut current=pre;let len=parts.len();
        for (i,(b,value)) in parts.into_iter().enumerate(){
            let(source,key)=match b{Some(b)=>(self.buffs.insts[b as usize].source,self.buffs.spec_of(b).key.clone()),None=>(Some(uid),"base_hp_recovery".into())};
            let next=if i+1==len{post}else{(current+(post-pre).mul(value.div(total))).min(post)};
            let me=self.world.uref(uid);let src=source.map(|o|self.world.uref(o));
            self.emit(Kind::Heal,src,Some(me),||Payload::Raw{
                logic:json!({"reason":"hp_recovery","effect":key,"buff":b,"amount":(next-current).to_f64(),"modifiers":modifiers}).as_object().unwrap().clone(),
                pre:json!({"hp":current.to_f64()}).as_object().unwrap().clone(),post:json!({"hp":next.to_f64()}).as_object().unwrap().clone()
            });self.stats_heal(source,next-current);current=next;
        }
    }

    /// Entry used by environment/tile hosts. It goes through the ordinary
    /// modifier events, source-independent C3 filters, HP-zero/death, and
    /// SP callbacks; only the native flag differs from other damage.
    pub(crate) fn environment_damage(&mut self, source: Option<Uid>, target: Uid, value: Fp, dtype: crate::data::DamageType) -> bool {
        let p = crate::systems::damage::NodePacket { attack_type: None, src: source, at: target, dst: target, atk: value, dtype, calc: false, skip: false, unhurtable: true, ignore_for_sp: false };
        self.node_damage_with_shared(p, ENVIRONMENT_DAMAGE)
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod p001_tests {
    use crate::{battle::{Battle,BattleOpts},event::NullSink,fp::Fp,snapshot::{Snapshot,Direction},data::Cell};
    fn field()->(Battle<NullSink>,u32) {
        let mut s=Snapshot::from_json(include_str!("../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
        s.level_id="Obt/Roguelike/RO3/level_rogue3_2-2".into();s.deploy_script.clear();
        let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&s,NullSink,false,BattleOpts::default()).unwrap();
        let alias="trap_013_blower#2";
        b.try_activate_predefined(alias).unwrap();
        let u=(b.world.len()-1)as u32;
        assert_eq!(b.world.unit_meta[u as usize].id,"trap_013_blower");
        assert!(!b.refused.iter().any(|(_,e)|e.contains("blower")),"{:?}",b.refused);
        (b,u)
    }
    // TEXT sktok_blower: 向前方3格吹出气流；同向部署的干员攻击提升，逆向降低。
    #[test]
    fn airflow_positive_same_and_opposite_deployment() {
        for (dir,scale) in [(Direction::Right,1.3),(Direction::Left,0.7)] {
            let(mut b,_)=field();let base=b.ops[0].atk;
            let u=b.deploy_squad_unit(0,Cell{row:5,col:2},dir,0)as usize;
            for _ in 0..4{b.tick();}
            assert!((b.world.stats[u].atk.to_f64()-base.to_f64()*scale).abs()<0.001,"atk {:?} base {:?} refused {:?}",b.world.stats[u].atk,base,b.refused);
            assert!(!b.refused.iter().any(|(_,e)|e.contains("blower")),"{:?}",b.refused);
        }
    }
    // TEXT sktok_blower: 前方3格；范围外和垂直部署不改变攻击。
    #[test]
    fn airflow_negative_outside_range_and_vertical_deployment() {
        for (cell,dir) in [(Cell{row:5,col:5},Direction::Right),(Cell{row:5,col:2},Direction::Up)] {
            let(mut b,_)=field();let base=b.ops[0].atk;
            let u=b.deploy_squad_unit(0,cell,dir,0)as usize;
            for _ in 0..4{b.tick();}
            assert_eq!(b.world.stats[u].atk,base);
        }
    }
    // TEXT sktok_blower: 同向移动敌人加速、逆向减速；垂直移动无加成。
    #[test]
    fn airflow_enemy_tracks_movement_intent() {
        let(mut b,_)=field();
        let e=loop {
            b.tick();
            if let Some(&e)=b.live_enemies.first(){break e;}
            assert!(b.frame<1800,"enemy did not spawn");
        };
        for _ in 0..60{b.tick();}
        let u=e as usize;
        b.world.mover[u]=None;b.world.steer[u]=None;b.world.native_cursor[u]=None;
        b.world.pos[u]=(Fp::from_int(2),Fp::from_int(5));
        let base=b.world.attrs[u].raw[crate::attributes::Attr::MoveSpeed.idx()];
        for (direction,scale) in [((1.,0.),1.8),((-1.,0.),0.5),((0.,1.),1.)] {
            b.world.native_facing[u].last_move_dir=direction;
            // Authored enemy aura rechecks direction every 0.3 seconds.
            for _ in 0..16{b.tick();}
            let actual=b.world.attrs[u].get(crate::attributes::Attr::MoveSpeed);
            assert!((actual.to_f64()-base.to_f64()*scale).abs()<0.001,"speed {:?} base {:?} refused {:?}",actual,base,b.refused);
        }
    }

}
