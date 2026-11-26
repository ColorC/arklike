//! Native ToggleablePassiveAbilityGroup: explicit child references, not GO ancestry.
use crate::prefab::{Comp, EnemyPrefab};
use serde::Deserialize;
use serde_json::Value;
use std::sync::OnceLock;

pub const TOGGLE_GROUP: u32 = 65536;

#[derive(Clone, Debug)]
pub struct Config {
    pub children: Vec<(String, String)>,
    pub detach_false: bool,
    /// T10b: the group is an `ActiveAbilityWrapper` (`_wrappedAbilities`):
    /// children attach only when a node casts it by name
    /// (TriggerAbility `_castDirectly` -> OnSpellStart ) and detach
    /// on InterruptAbility (OnCastEnd ).
    pub wrapper: bool,
    pub buff_filter:Option<(String,bool)>,
}

#[derive(Clone, Debug)]
pub enum Binding {
    Group(Config),
    Child { parent: String },
}

#[derive(Deserialize)]
struct Record { path: String, class: String, fields: Value }
#[derive(Deserialize)]
struct Assets { components: Vec<Record> }
fn assets() -> &'static Assets {
    static DATA: OnceLock<Assets> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut data: Assets = serde_json::from_str(crate::rule_data_str!("toggle_group_assets.json")).expect("current toggle group asset schema");
        let all: Assets = serde_json::from_str(crate::rule_data_str!("filter_buff_checker_inputs.json")).expect("buff checker class census");
        for c in all.components {
            // Existing current81 captures take precedence over older bindings.
            if !data.components.iter().any(|old| old.path == c.path && old.class == c.class) {
                data.components.push(c);
            }
        }
        data
    })
}

fn reference(v: &Value) -> Option<(String, String)> {
    let (p, c) = v.get("$ref")?.as_str()?.rsplit_once('#')?;
    Some((p.into(), c.into()))
}
fn zero(v: &Value) -> bool { v == &Value::from(0) || v == &Value::from(0.0) || v == &Value::from(false) }

/// Enrich only exact current81 tuples. Unknown or nonzero options remain visible
/// to the strict compiler. Raw BuffData is converted through the existing adapter.
pub fn prepare(p: &EnemyPrefab) -> EnemyPrefab {
    let mut out = p.clone();
    for c in &mut out.comps {
        let Some(a) = assets().components.iter().find(|a| a.path == c.path && a.class == c.class) else { continue };
        let Some(fields) = a.fields.as_object() else { continue };
        c.opts.clear();
        c.buffs.clear();
        for (k, v) in fields {
            if !c.class.ends_with("TargetValidator") && matches!(k.as_str(), "_buffs" | "_passiveBuffs" | "_unmanagedBuffsWhenToggleOn" | "_buffsWhenToggleOff") {
                if let Some(bs) = v.as_array() { c.buffs.insert(k.clone(), bs.iter().map(crate::prefab::buff_of).collect()); }
                else { c.opts.insert(k.clone(), v.clone()); }
                continue;
            }
            // Serialized enabled and ordinary base defaults are checked by
            // binding/base_options, rather than silently treating them absent.
            if c.class == "AdvancedCompoundToggleChecker" && k == "m_Enabled" && v.as_i64() == Some(1) { continue; }
            if c.class == "GlobalAuraAbility" {
                if ordinary_base(k, v) { continue; }
                if matches!(k.as_str(), "_onlyDetectCurrentMapLayer" | "_listenUnitRebornEvent" | "_tryRemoveBuffFirstWhenReborn" | "_useDurableRallyPointLikeSwitch" | "_forceRemoveAllBuffsByKey" | "_excludeReborningEntity" | "_clearBuffsWhenDisappear") && zero(v) { continue; }
                if k == "_effects" && v.as_array().is_some_and(Vec::is_empty) { continue; }
            }
            if c.class.ends_with("TargetValidator") && k == "m_Enabled" && v.as_i64() == Some(1) { continue; }
            c.opts.insert(k.clone(), v.clone());
        }
        // A null selector is no selector; preserving Some(null) would make the
        // old sparse parser mistake this for an unimplemented selection host.
        if c.class == "ToggleablePassiveAbilityGroup" && c.opts.get("_selector").is_some_and(Value::is_null) { c.opts.remove("_selector"); }
    }
    out
}

fn ordinary_base(k: &str, v: &Value) -> bool {
    match k {
        "m_Enabled" => v.as_i64() == Some(1),
        "_metadata" => v.get("namedAsAlias").and_then(Value::as_str) == Some("") && v.get("blackboardPrefix").and_then(Value::as_str) == Some(""),
        "_overrideSignalId" => v.as_str() == Some(""),
        "_selector" => v.is_null(),
        "_interruptAbilityOnDetach" | "_ignoreIfOwnerDead" | "_forceAsDmgOrHealAbility" => zero(v),
        _ => false,
    }
}

pub fn parent_for(p: &EnemyPrefab, path: &str, class: &str) -> Option<String> {
    p.comps.iter().filter(|a| a.class == "ToggleablePassiveAbilityGroup").find_map(|a| {
        a.opts.get("_abilities")?.as_array()?.iter().any(|r| reference(r).is_some_and(|(p,c)| p == path && c == class)).then(||a.path.clone())
    })
}

/// T10b: the `ActiveAbilityWrapper` object whose `_wrappedAbilities` names
/// `path#class` (`Ability.SetData` gives every wrapped ability the
/// wrapper's own data/blackboard; `Ability.Attach` on OnSpellStart).
pub fn wrapper_parent_for(p: &EnemyPrefab, path: &str, class: &str) -> Option<String> {
    {}
    p.comps.iter().filter(|a| a.class == "ActiveAbilityWrapper").find_map(|a| {
        a.opts.get("_wrappedAbilities")?.as_array()?.iter().any(|r| reference(r).is_some_and(|(p,c)| p == path && c == class)).then(||a.path.clone())
    })
}

pub fn binding(p: &EnemyPrefab, a: &Comp) -> Result<Option<Binding>, String> {
    if a.class == "ActiveAbilityWrapper" {
        {}
        return wrapper_binding(a).map(|c| c.map(Binding::Group));
    }
    if a.class != "ToggleablePassiveAbilityGroup" {
        if let Some(parent) = wrapper_parent_for(p, &a.path, &a.class) { return Ok(Some(Binding::Child { parent })); }
        return Ok(parent_for(p, &a.path, &a.class).map(|parent|Binding::Child { parent }));
    }
    for (k,v) in &a.opts {
        if ordinary_base(k,v) || matches!(k.as_str(), "_checker" | "_abilities") { continue; }
        if k=="_interruptAbilityOnDetach"&&matches!(a.opt_i64(k),0|1){continue;}
        if k == "_attachPassiveBuffsOnDummy" && v.as_i64() == Some(1) { continue; }
        if k == "_setToggleFalseOnDetached" && matches!(v.as_i64(),Some(0|1)) { continue; }
        if k == "_isInverseToggle" && zero(v) { continue; }
        return Err(format!("ToggleablePassiveAbilityGroup unsupported {k}"));
    }
    if a.buffs.values().any(|v|!v.is_empty()) { return Err("ToggleablePassiveAbilityGroup nonempty own buff lists not hosted".into()); }
    let checker = a.opts.get("_checker").and_then(reference).ok_or("ToggleablePassiveAbilityGroup missing original checker")?;
    let buff_filter=if checker.1=="FilterBuffToggleChecker" {
        let c=p.at(&checker.0).find(|c|c.class==checker.1).ok_or("buff toggle checker missing")?;
        let key=c.opt_str("_buffKey").to_string();if key.is_empty(){return Err("buff toggle key missing".into());}
        Some((key,c.opt_i64("_excludeBuff")!=0))
    }else{None};
    if checker.1 != "AdvancedCompoundToggleChecker" && buff_filter.is_none() { return Err(format!("ToggleablePassiveAbilityGroup checker {} not hosted",checker.1)); }
    let raw = a.opts.get("_abilities").and_then(Value::as_array).ok_or("ToggleablePassiveAbilityGroup original ordered children missing")?;
    let mut children = Vec::new();
    for v in raw {
        let r = reference(v).ok_or("ToggleablePassiveAbilityGroup null/unknown child reference")?;
        if !matches!(r.1.as_str(), "GlobalAuraAbility" | "AuraAbility" | "PassiveBuffAbility" | "EmptyAbility") { return Err(format!("ToggleablePassiveAbilityGroup child {} not hosted",r.1)); }
        if p.comps.iter().filter(|c|c.path == r.0 && c.class == r.1).count() != 1 { return Err(format!("ToggleablePassiveAbilityGroup child {:?} identity ambiguous/missing",r)); }
        if r.1 == "GlobalAuraAbility" && p.at(&r.0).any(|c|c.class == r.1 && c.opt_i64("_forceTick") != 0) {
            return Err("ToggleablePassiveAbilityGroup ticking child requires complete Entity cached iterator".into());
        }
        if children.contains(&r) { return Err("ToggleablePassiveAbilityGroup duplicate child reference not hosted".into()); }
        children.push(r);
    }
    Ok(Some(Binding::Group(Config { children, detach_false:a.opt_i64("_setToggleFalseOnDetached") != 0, wrapper: false, buff_filter })))
}

/// T10b ActiveAbilityWrapper (`EasyToStartAbility`): the wrapper's own options
/// read by DoSetData / OnSpellStart / OnCastEnd
///  / StopAffect / get_cooldown /
/// get_preDelay / _GetLifeTime. Only an infinite
/// wrapper (`_isInfinity`, lifeTime = FP.MaxValue) whose children are compiled
/// ability objects of known classes is hosted: its cast attaches exactly the
/// `_wrappedAbilities` and the interruption detaches them, with no finite
/// `_durationKey` countdown / `_enableUpdateCooldown` timer to run.
fn wrapper_binding(a: &Comp) -> Result<Option<Config>, String> {
    for k in a.opts.keys() {
        // AbilityStandard / EasyToStartAbility base fields at their serialized
        // values carry no wrapper rule (the wrapper's own load is the data and
        // blackboard hand-down in DoSetData L27-58).
        if matches!(k.as_str(), "_wrappedAbilities" | "_isInfinity" | "_durationKey" | "_preDelay" | "_enableUpdateCooldown") { continue; }
        // T11b: `_attachPassiveBuffsOnDummy` (Ability field +0x49) only decides
        // whether Ability.DoAttach attaches the ability's own passive buffs on a
        // dummy owner; the hosted wrapper has no own buffs (checked below), so
        // either value attaches nothing.
        if k == "_attachPassiveBuffsOnDummy" { continue; }
        // T11b: `_resetCdStrategy` is Ability.FinishIfNot's `resetCd` choice
        // ( L53 UpdateCooldownWhenFinish(reason, resetCd)) and
        // `_interruptAbilityOnDetach` is Ability.DoDetach's interrupt of a
        // running cast. The hosted wrapper never runs UpdateCooldown
        //  (infinite life time, no cooldown host) and its only
        // detach is the interrupt itself; the shipped 0/1 values therefore have
        // no rule to apply, any other value refuses.
        if matches!(k.as_str(), "_resetCdStrategy" | "_interruptAbilityOnDetach") {
            if matches!(a.opt_i64(k), 0 | 1) { continue; }
            return Err(format!("ActiveAbilityWrapper {k} {}", a.opt_i64(k)));
        }
        // T11b: `_waitForAttackEvent` makes EasyToStartAbility wait for the
        // owner's attack-finish event before OnSpellStart, i.e. the cast does
        // not start on its own clock. That host is not restored, so the field
        // refuses instead of being dropped.
        if k == "_waitForAttackEvent" {
            if a.opt_i64(k) == 0 { continue; }
            return Err("ActiveAbilityWrapper _waitForAttackEvent".into());
        }
        // `_interuptIfTargetDead` / `_ignoreIfOwnerDead` / `_forceAsDmgOrHealAbility`
        // are AbilityStandard fields with no wrapper rule at their serialized 0.
        if matches!(k.as_str(), "_interuptIfTargetDead" | "_ignoreIfOwnerDead" | "_forceAsDmgOrHealAbility") {
            if a.opt_i64(k) == 0 { continue; }
            return Err(format!("ActiveAbilityWrapper {k}"));
        }
        if k == "_selector" { continue; }
        return Err(format!("ActiveAbilityWrapper unsupported {k}"));
    }
    if a.opts.get("_selector").is_some_and(|v| !v.is_null()) { return Err("ActiveAbilityWrapper _selector".into()); }
    if a.opt_i64("_isInfinity") != 1 {
        return Err("ActiveAbilityWrapper finite lifetime (_durationKey / cooldown host not restored)".into());
    }
    if a.opt_f64("_preDelay") != 0.0 { return Err("ActiveAbilityWrapper _preDelay".into()); }
    if a.opt_i64("_enableUpdateCooldown") != 0 {
        return Err("ActiveAbilityWrapper _enableUpdateCooldown".into());
    }
    if a.buffs.values().any(|v|!v.is_empty()) || !a.nodes.is_empty() {
        return Err("ActiveAbilityWrapper own buffs/actions".into());
    }
    let raw = a.opts.get("_wrappedAbilities").and_then(Value::as_array).ok_or("ActiveAbilityWrapper _wrappedAbilities missing")?;
    if raw.is_empty() { return Err("ActiveAbilityWrapper empty _wrappedAbilities".into()); }
    let mut children = Vec::new();
    for v in raw {
        let r = reference(v).ok_or("ActiveAbilityWrapper null/unknown child reference")?;
        if children.contains(&r) { return Err("ActiveAbilityWrapper duplicate child reference".into()); }
        children.push(r);
    }
    Ok(Some(Config { children, detach_false: true, wrapper: true, buff_filter:None }))
}

/// Metadata prefix is independent of the group's signalId child suffix.
pub fn inherited_talent<'a>(p: &'a EnemyPrefab, path: &str, class: &str) -> Option<&'a Comp> {
    let parent = parent_for(p,path,class)?;
    p.comps.iter().filter(|c|c.kind == "talent" && (c.path == parent || parent.starts_with(&format!("{}/",c.path)))).max_by_key(|c|c.path.len())
}

/// T10b: the Talent container of an `ActiveAbilityWrapper`, for the wrapped
/// abilities' blackboard (`Talent.GetBlackboard` -> every attached ability).
pub fn wrapper_talent<'a>(p: &'a EnemyPrefab, path: &str, class: &str) -> Option<&'a Comp> {
    let parent = wrapper_parent_for(p,path,class)?;
    p.comps.iter().filter(|c|c.kind == "talent" && (c.path == parent || parent.starts_with(&format!("{}/",c.path)))).max_by_key(|c|c.path.len())
}
