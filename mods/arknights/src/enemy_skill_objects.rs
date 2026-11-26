//! T12b: original EnemySkill objects and their ESkillData associations.
//! This closes data binding only. Mode selection, native priority sorting,
//! trigger/ability Init and cast/finish hosts are not inferred from this list.
use crate::{data::EnemyTemplate, enemy_skill::EnemySkillImpl, fp::Fp};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ObjectRef {
    #[serde(rename = "$ref")]
    pub reference: String,
}

// No serde default: missing serialized input must not become an authored zero
// or null. Option fields also need a deserializer to require field presence.
fn required_nullable<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ObjectRef>, D::Error> {
    Option::deserialize(d)
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(rename = "m_Enabled")]
    pub enabled: i32,
    #[serde(rename = "_familyMask")]
    pub family_mask: i32,
    #[serde(rename = "_trigger", deserialize_with = "required_nullable")]
    pub trigger: Option<ObjectRef>,
    #[serde(rename = "_checkParentActive")]
    pub check_parent_active: i32,
    #[serde(rename = "_maxTriggerTime")]
    pub max_trigger_time: i32,
    #[serde(rename = "_resetMainAbilityCdWhenCastEnd")]
    pub reset_main_ability_cd: i32,
    #[serde(rename = "_resetCdWaitFirstPeriod")]
    pub reset_cd_wait_first: i32,
    #[serde(rename = "_overwriteInitCooldown")]
    pub overwrite_init_cooldown: i32,
    #[serde(rename = "_ignoreSilence")]
    pub ignore_silence: i32,
    #[serde(rename = "_immuneStunWhenAffecting")]
    pub immune_stun_when_affecting: i32,
    #[serde(rename = "_addEnemyIdToSignalId")]
    pub add_enemy_id_to_signal: i32,
    #[serde(rename = "_castLikeAttack")]
    pub cast_like_attack: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SkillObject {
    pub class: String,
    pub path: String,
    #[serde(rename = "cid", alias = "path_id")]
    pub path_id: i64,
    pub component_ordinal: usize,
    // Asset containment only; overlapping mode refs are preserved, not resolved
    // into a guessed runtime parentMode or active-mode decision.
    pub containing_modes: Vec<usize>,
    pub skill_key: String,
    pub settings: Settings,
    pub extra_settings: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub schema: String,
    pub enemies: BTreeMap<String, Vec<SkillObject>>,
}

pub fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| serde_json::from_str(crate::rule_data_str!("enemy_skill_objects.json"))
        .expect("complete EnemySkill object asset"))
}

/// The EnemySkill objects of `key`; a grafted key (C14,
/// [`crate::prefab::graft_parts`]) has the base's objects, then each
/// donor's objects under the grafted paths with no containing mode.
pub fn objects(key: &str) -> Option<&'static Vec<SkillObject>> {
    let c = catalog();
    if let Some(v) = c.enemies.get(key) {
        return Some(v);
    }
    let (base, paths) = crate::prefab::graft_parts(key)?;
    crate::prefab::graft_cache("skill_objects", key, || {
        let mut v = c.enemies.get(base)?.clone();
        for p in paths {
            let donor = c.enemies.get(p.split('/').next()?)?;
            v.extend(donor.iter().filter(|o| crate::prefab::under(&o.path, p)).map(|o| SkillObject { containing_modes: Vec::new(), ..o.clone() }));
        }
        Some(v)
    })
}

#[derive(Clone, Debug)]
pub struct BoundSkillObject {
    pub object: SkillObject,
    /// OnAwake's original UnitMode reference; independent of active/enabled.
    pub parent_mode: crate::enemy_skill_modes::ParentMode,
    /// None is the native missing-row disable branch, not a failed cast.
    pub row_index: Option<usize>,
    /// Argument to Init's first-period Reset, not an initialized runtime timer.
    pub init_cooldown: Option<Fp>,
    /// Present only for a singleton accepted by the existing execution host.
    pub implementation_index: Option<usize>,
    pub refusal: Option<String>,
    /// Original LevelBranchTrigger SetData; does not admit its cast Host.
    pub branch_trigger: Option<Result<crate::level_branch_trigger::Plan, String>>,
    /// Original behaviour instances; their native SetData/cast/tick Host is
    /// still required. A fresh plan has pending=None, never a guessed false.
    pub after_affecting: Option<Result<Vec<crate::after_affecting::Bound>, String>>,
}

// [STUB Enemy._AssignSkill ] The loaded game tables are zh_CN.
// ASCII casing in these tables includes I -> i. Non-ASCII case changes
// remain outside this fixed culture contract.
// Lookup by an action node remains exact, independently of row binding.
fn same_key(a: &str, b: &str) -> Result<bool, &'static str> {
    if a == b { return Ok(true); }
    if !a.is_ascii() || !b.is_ascii() { return Err("skill_key+culture_host (non-ASCII 06012af0)"); }
    Ok(a.eq_ignore_ascii_case(b))
}

pub fn bind(objects: &[SkillObject], rows: &[Value]) -> Result<Vec<BoundSkillObject>, &'static str> {
    let mut keys = Vec::<(usize, &str)>::new();
    //  L113-159: null/empty prefabKey is not inserted. Duplicate
    // normalized keys need the concrete dictionary insertion callee; refuse
    // this unsupported input rather than silently taking first/last.
    for (i, row) in rows.iter().enumerate() {
        //  L113-114 throws for a null ESkillData object.
        if !row.is_object() { return Err("skill_data+invalid_input"); }
        let key = match &row["prefabKey"] {
            Value::Null => continue,
            Value::String(k) if k.is_empty() => continue,
            Value::String(k) => k.as_str(),
            _ => return Err("skill_key+invalid_input"),
        };
        for (_, prior) in &keys {
            if same_key(key, prior)? { return Err("skill_key+duplicate_data_host (06012af0)"); }
        }
        keys.push((i, key));
    }
    //  L172-251 iterates original objects, does not create one per row.
    // +0x230 -> slot 15 -> EnemySkill.AssignData (virtual-dispatch).
    // The final native priority sort is deliberately not represented here.
    objects.iter().map(|object| {
        let mut row_index = None;
        for &(i, key) in &keys {
            if same_key(&object.skill_key, key)? { row_index = Some(i); break; }
        }
        let init_cooldown = if let Some(i) = row_index {
            //  L61-76: signed override <0 reads data.initCooldown;
            // otherwise converts the explicit integer (including 0) to float.
            let value = if object.settings.overwrite_init_cooldown < 0 {
                rows[i]["initCooldown"].as_f64().ok_or("skill_init+missing_data (06010304)")? as f32
            } else { object.settings.overwrite_init_cooldown as f32 };
            if !value.is_finite() { return Err("skill_init+nonfinite_data"); }
            Some(Fp::from_f32(value))
        } else { None };
        let branch_trigger = {
            object.settings.trigger.as_ref().filter(|r| r.reference.ends_with("#LevelBranchTrigger"))
                .and_then(|r| row_index.map(|index| crate::level_branch_trigger::bind_reference(&r.reference, rows[index].get("blackboard"))))
        };
        //  AssignData binds a real ESkillData object before its ability
        // behaviours can receive SetData ( L34-35). Preserve inputs,
        // but do not execute that call without its actual ability/base Host.
        let after_affecting = if row_index.is_some() {
            Some(crate::after_affecting::bind_skill(&object.path).and_then(|inputs| {
                if !inputs.is_empty() && objects.iter().filter(|o| o.path == object.path).count() > 1 {
                    Err("BuffAfterAffecting ambiguous native GameObject identity".into())
                } else { Ok(inputs) }
            }))
        } else { None };
        Ok(BoundSkillObject { object: object.clone(), parent_mode: crate::enemy_skill_modes::ParentMode::Unresolved, row_index, init_cooldown,
            implementation_index: None, refusal: None, branch_trigger, after_affecting })
    }).collect()
}

pub(crate) fn compile(t: &mut EnemyTemplate) {
    //  L164-171 clears the old enabled list before rebinding.
    t.skills.clear();
    t.skill_refused.clear();
    t.skill_objects.clear();
    let Some(objects) = objects(&t.prefab) else {
        t.skill_refused.push("objects (EnemySkill serialized input missing)".into());
        return;
    };
    let mut bound = match bind(objects, &t.skills_raw) {
        Ok(v) => v,
        Err(e) => { t.skill_refused.push(format!("objects ({e})")); return; }
    };
    {
        match crate::enemy_skill_modes::resolve(&t.prefab, objects) {
            Ok(parents) => {
                for (b, parent) in bound.iter_mut().zip(parents) { b.parent_mode = parent; }
            }
            Err(why) => {
                // A missing native identity cannot silently turn into Root.
                t.skill_refused.push(format!("objects ({why})"));
                for b in &mut bound { b.refusal = Some(why.clone()); }
                t.skill_objects = bound;
                return;
            }
        }
    }
    let mut active_dependencies=crate::prefab::get().enemy(&t.prefab).map(|p|crate::enemy_active_buff::dependencies(t,p)).unwrap_or_default();
    if let Some(p)=crate::prefab::get().enemy(&t.prefab){
        active_dependencies.extend(crate::enemy_passive_templates::skill_dependencies(t,p));
        active_dependencies.extend(crate::enemy_toggle_checkers::dependencies(t,p,true));
    }
    for (row_index, row) in t.skills_raw.iter().enumerate() {
        let key = row["prefabKey"].as_str().unwrap_or("");
        if key.is_empty() { continue; }
        let instances: Vec<_> = bound.iter().enumerate()
            .filter(|(_, b)| b.row_index == Some(row_index)).map(|(i, _)| i).collect();
        if instances.is_empty() {
            // : unused data cannot manufacture an EnemySkill object.
            // Disabled is census bookkeeping only; no runtime instance ticks.
            {
                t.skills.push(EnemySkillImpl::Disabled { prefab_key: key.into() });
            }
            continue;
        }
        for &i in &instances {
            let object = &bound[i].object;
            let during = crate::prefab::get().enemy(&t.prefab).is_some_and(|p|p.at(&object.path).any(|c|matches!(c.class.as_str(),"BuffDuringCastingFixed"|"BuffDuringCasting")) || (p.comps.iter().any(|c|c.class=="BuffDuringCastingFixed") && crate::enemy_casting_buff::has_cast_host(p,&object.path)));
            let mut casting_detail=None;
            let animated = crate::prefab::get().enemy(&t.prefab)
                .is_some_and(|p| crate::enemy_empty_animated::owns(p, &object.path));
            let active = crate::prefab::get().enemy(&t.prefab)
                .is_some_and(|p| p.at(&object.path).any(|c| c.class == "ActiveBuffAbility"));
            let event_skill=crate::prefab::get().enemy(&t.prefab).is_some_and(|p|crate::enemy_passive_event_hosts::is_devour_skill(p,&object.path));
            // [STUB BuffToOwner] The cast's owner behaviours must execute on
            // the ordinary start/spell/end path, including invisible attacks.
            let owner_events=crate::prefab::get().enemy(&t.prefab).is_some_and(|p|p.at(&object.path).any(|c|matches!(c.class.as_str(),"BuffToOwner"|"ActionToOwner")));
            let result = if crate::prefab::get().enemy(&t.prefab).is_some_and(|p|crate::enemy_projectile_payload_hosts::owns(p,&object.path) || crate::enemy_skill_object_hosts::owns(p,&object.path) || crate::enemy_target_range_selector_hosts::owns(p,&object.path)) || during || animated || active || event_skill || owner_events || active_dependencies.iter().any(|key|key.eq_ignore_ascii_case(&object.skill_key)) {
                crate::enemy_casting_buff::compile_skill(t,row,object)
                    .map(|mut plan|{if event_skill {plan.max_trigger=1;plan.auto=true;plan.trigger=None;plan.selector=None;plan.min_targets=0;}plan})
                    .map(|plan|EnemySkillImpl::CastingBuff {plan:std::sync::Arc::new(plan)})
                    .map_err(|why|{casting_detail=Some(why);"casting_buff+payload"})
            } else if bound[i].after_affecting.as_ref().is_some_and(Result::is_err) {
                Err("object+BuffAfterAffecting_input (06016fac)")
            } else if let Some(branch) = &bound[i].branch_trigger {
                //  must still call CheckAvailable, then Search; no
                // readiness-only plan may stand in for the ability cast chain.
                Err(if branch.is_ok() { "object+LevelBranchTrigger_cast_host (0601030b,0601269c)" }
                    else { "object+LevelBranchTrigger_input (0601269d)" })
            } else if object.class != "EnemySkill" {
                Err("object+derived_AssignData_host (06010326)")
            } else if instances.len() > 1 {
                //  L36-66: null trigger requires allowNoTrigger, not
                // an autonomous cooldown cast. only ticks a timer.
                Err("object+per_instance_mode_cast_host (0601030b,06012a8b)")
            } else {
                classify_bound(t, row, object)
            };
            match result {
                Ok(s) => { bound[i].implementation_index = Some(t.skills.len()); t.skills.push(s); }
                Err(e) => {
                    let detail = casting_detail.as_ref().or_else(||bound[i].after_affecting.as_ref().and_then(|r| r.as_ref().err())
                        .or_else(|| bound[i].branch_trigger.as_ref().and_then(|r| r.as_ref().err()))
                        ).map(String::as_str).unwrap_or("");
                    let why = format!("object={}#{}: {e} {detail}", object.path, object.path_id);
                    // Preserve the existing key/reason prefix for census;
                    // retain the exact instance in the runtime refusal detail.
                    t.skill_refused.push(format!("{key} ({e}) [object={}#{}] {detail}", object.path, object.path_id));
                    bound[i].refusal = Some(why);
                }
            }
        }
    }
    // Literal casting plans also receive ordinary TriggerEnemySkill handles.
    for skill in &t.skills {
        if let EnemySkillImpl::CastingBuff{plan}=skill {
            if !t.comp.abilities.iter().any(|a|a.path==plan.path&&matches!(a.kind,crate::component::CKind::SkillCast{..})) {
                t.comp.abilities.push(crate::enemy_casting_buff::component(plan,plan.family_mask));
            }
        }
    }
    t.skill_objects = bound;
}

pub(crate) fn classify_bound(t: &EnemyTemplate, row: &Value, object: &SkillObject) -> Result<EnemySkillImpl, &'static str> {
    let mut p = crate::prefab::get().enemy(&t.prefab).ok_or("object+no_prefab")?.clone();
    if p.skill(&object.skill_key).is_none() {
        return Err("object+ability_binding_host (06010317)");
    }
    let es = p.comps.iter_mut().find(|c| c.path == object.path && c.class == object.class)
        .ok_or("object+component_input_mismatch")?;
    // The old sparse opts omitted authored zero. Supply the exact Init input
    // to every existing EnemySkill classifier, including cooldown cast/group.
    es.opts.insert("_overwriteInitCooldown".into(), object.settings.overwrite_init_cooldown.into());
    // : an authored 0 means used-up at count 0; sparse opts omitted it.
    {
        es.opts.insert("_maxTriggerTime".into(), object.settings.max_trigger_time.into());
    }
    crate::enemy_skill::classify_with_prefab(t, row, &p)
}

/// The checkActivate=false subchain of TryFindFirstEnabledEnemySkill.
///  L50-84 compares skillKey with String.op_Equality, not ToLower.
/// A unique match is independent of the unhosted priority sort. Multiple
/// matches require that sort; neither mode nor component order resolves it.
pub(crate) fn unique_enabled<'a>(bound: &'a [BoundSkillObject], name: &str)
    -> Result<Option<&'a BoundSkillObject>, &'static str>
{
    let mut matches = bound.iter().filter(|b| b.row_index.is_some() && b.object.skill_key == name);
    let result = matches.next();
    if matches.next().is_some() { return Err("lookup+priority_order_host (06012af0,06012af4)"); }
    Ok(result)
}

/// [STUB EnemySkill.TryFindFirstEnabledEnemySkill] Multiple mode variants
/// carry the same written skill. Prefer its actual current-mode object, then
/// a shared object; no unspecified priority/tie is invented within either set.
pub(crate) fn unique_enabled_in_mode<'a>(bound:&'a [BoundSkillObject],name:&str,mode:Option<u8>)
    ->Result<Option<&'a BoundSkillObject>,&'static str>
{
    let Some(mode)=mode else{return unique_enabled(bound,name);};
    let matches=bound.iter().filter(|b|b.row_index.is_some()&&b.object.skill_key==name).collect::<Vec<_>>();
    let choose=|candidates:Vec<&'a BoundSkillObject>|->Result<Option<&'a BoundSkillObject>,&'static str>{
        if candidates.len()>1{return Err("lookup+priority_order_host (multiple current-mode/shared objects)");}
        Ok(candidates.first().copied())
    };
    let current=matches.iter().copied().filter(|b|b.object.containing_modes.contains(&(mode as usize))).collect::<Vec<_>>();
    if !current.is_empty(){return choose(current);}
    let shared=matches.iter().copied().filter(|b|b.object.containing_modes.is_empty()).collect::<Vec<_>>();
    if !shared.is_empty(){return choose(shared);}
    unique_enabled(bound,name)
}

/// Connect the selected original EnemySkill to the existing C22 cast host.
/// This implements lookup only, not CheckAvailable, Attach or cast/finish.
pub(crate) fn lookup_component(t: &EnemyTemplate, name: &str) -> Result<Option<usize>, String> {
    lookup_component_in_mode(t,name,None)
}
pub(crate) fn lookup_component_in_mode(t:&EnemyTemplate,name:&str,mode:Option<u8>)->Result<Option<usize>,String>{
    let objects = objects(&t.prefab).ok_or("lookup+objects_missing")?;
    //  L172-251: only row-bound original objects enter +0x4e0.

    // cached skill_objects; a compiled SkillCast cannot manufacture a member.
    let bound = bind(objects, &t.skills_raw)?;
    let Some(selected) = unique_enabled_in_mode(&bound, name, mode)? else { return Ok(None); };
    // C22 still uses a path-based ability handle. Prove that path identifies
    // this original object, rather than collapsing distinct same-name GOs.
    if objects.iter().filter(|o| o.path == selected.object.path).count() != 1 {
        return Err("lookup+ability_identity_host (06010317)".into());
    }
    let mut compiled = t.comp.abilities.iter().enumerate().filter(|(_, a)|
        a.path == selected.object.path
        && matches!(&a.kind, crate::component::CKind::SkillCast { alias, .. } if alias == name));
    let Some((index, _)) = compiled.next() else {
        return Err(format!("lookup+cast_host object={}#{}", selected.object.path, selected.object.path_id));
    };
    if compiled.next().is_some() { return Err("lookup+duplicate_ability_host".into()); }
    Ok(Some(index))
}
