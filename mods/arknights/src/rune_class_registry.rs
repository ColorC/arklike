//! Strict subset of the original legacy Rune factory's registration query.
//!
//! PC91 CreateFromLegacy2573240 copies key/Blackboard and both selector masks,
//! then initializes masks/filters before CreateLegacyRune.d7dc20 clones the
//! data and calls _CreateInternal.d7f920. A dictionary miss there returns null;
//! it never constructs a Rune or changes valid, queue or targetMask.
//!
//! This is NOT the complete CreateFromLegacy/clone/Init/VerifySelf Host. Only
//! an explicitly empty or null original Blackboard is admitted: masks3800
//! guard null; TryGetString23799c0 traverses no entries for an empty list;
//! filters3420/36a0 retain null filters. There is no enum parsing, managed
//! comparison or string splitting on that branch. Nonempty input still
//! requires those original shared Hosts, regardless of registry membership.
//! No source list, mask or key is manufactured when an input field is absent.
//!
//! Register and lookup use current-culture String.ToLower6020080. The known
//! fixed domain here is already-lowercase printable ASCII, including the
//! native empty string. Unicode, uppercase (especially culture-sensitive I)
//! and control characters explicitly require the original string Host.
//!
//! The complete source extraction has 102 builtin keys / 83 classes plus a
//! real Sandbox Register extension. A registered class is PENDING, never a
//! successful empty Rune. Full registered-class initialization, dynamic XLua
//! replacements and further runtime registrations are outside this subset.
//! The current A4 unregistered-row census is one valid empty-Blackboard row;
//! that is a data observation, not an identity-dependent runtime rule.

use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    Builtin,
    /// Known native public Register caller; retain as pending even when a
    /// caller has not supplied the Sandbox mode's activation state.
    SandboxExtension,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Admission {
    /// Registry membership only. No Rune.Init/VerifySelf or enabled state
    /// has been produced; an unimplemented class must keep its refusal.
    Registered { native_class: &'static str, origin: Origin },
    /// Original factory null branch, not a successfully initialized Rune.
    Unregistered,
}

#[derive(Deserialize)]
struct Entry { key: String, native_class: String }

#[derive(Deserialize)]
struct Input {
    schema: String,
    registration_call_count: usize,
    unique_key_count: usize,
    keys: Vec<String>,
    registrations: Vec<Entry>,
    external_extensions: Vec<Entry>,
}

struct Registration { native_class: String, origin: Origin }
struct Registry { entries: BTreeMap<String, Registration> }

fn fixed_key(key: &str) -> Result<&str, String> {
    if key.bytes().any(|b| !(0x20..=0x7e).contains(&b) || b.is_ascii_uppercase()) {
        return Err("RuneManager registry: String.ToLower current-culture Host unavailable outside lowercase printable ASCII".into());
    }
    Ok(key)
}

fn registry() -> Result<&'static Registry, String> {
    static REGISTRY: OnceLock<Result<Registry, String>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let input: Input = serde_json::from_str(crate::rule_data_str!("rune_builtin_registry.json"))
            .map_err(|e| format!("RuneManager original registry input: {e}"))?;
        if input.schema != "ak_game.rune-builtin-registry.v1"
            || input.registration_call_count != 102 || input.unique_key_count != 102
            || input.registrations.len() != 102 {
            return Err("RuneManager original registry version/census mismatch".into());
        }
        let keys: BTreeSet<_> = input.keys.iter().map(String::as_str).collect();
        if keys.len() != 102 || input.keys.len() != 102 {
            return Err("RuneManager original registry key census mismatch".into());
        }
        let mut entries = BTreeMap::new();
        for entry in input.registrations {
            fixed_key(&entry.key)?;
            if !keys.contains(entry.key.as_str()) || entry.native_class.is_empty() {
                return Err("RuneManager original registry class/key mapping missing".into());
            }
            if entries.insert(entry.key, Registration {native_class:entry.native_class, origin:Origin::Builtin}).is_some() {
                return Err("RuneManager original registry duplicate key (native Dictionary.Add)".into());
            }
        }
        // Preserve every known external key as pending. The loader must not
        // reinterpret a non-builtin registration as a known factory miss.
        for entry in input.external_extensions {
            fixed_key(&entry.key)?;
            if entry.native_class.is_empty() || entries.insert(entry.key,
                Registration {native_class:entry.native_class,origin:Origin::SandboxExtension}).is_some() {
                return Err("RuneManager original extension class/duplicate key invalid".into());
            }
        }
        Ok(Registry { entries })
    }).as_ref().map_err(Clone::clone)
}

/// Native factory dispatch is by registered Type, not by spelling:
/// RuneManager._CreateInternal (d7f920) looks up
/// `m_runeClasses[ToLower(key)]` and CreateInstance's that Type; the created
/// class (e.g. EAttribuesMul.DoPreprocessEnemy d74530) only reads
/// its Blackboard. The.cctor registers two spellings for 19 classes
/// (`ebuff_attribute`/`enemy_attribute_mul` -> EAttribuesMul,...). The
/// existing class Hosts dispatch on the long `char_`/`enemy_`/`global_`
/// spelling, so the short `?buff_` spelling of the same Type is routed to
/// that one Host instead of being refused as an unknown key.
pub(crate) fn host_spelling(key: &str) -> Result<Option<&'static str>, String> {
    let registry = registry()?;
    let Some(own) = registry.entries.get(key) else { return Ok(None) };
    if own.origin != Origin::Builtin { return Ok(None); }
    let short = |k: &str| ["cbuff_", "ebuff_", "gbuff_"].iter().any(|p| k.starts_with(p));
    if !short(key) { return Ok(None); }
    let mut same = registry.entries.iter()
        .filter(|(k, r)| r.origin == Origin::Builtin && r.native_class == own.native_class && !short(k))
        .map(|(k, _)| k.as_str());
    match (same.next(), same.next()) {
        (Some(host), None) => Ok(Some(host)),
        (None, _) => Ok(None),
        _ => Err(format!("RuneManager registry: {} has several long spellings", own.native_class)),
    }
}

fn required_i32(raw: &Value, field: &str) -> Result<i32, String> {
    raw.get(field).and_then(Value::as_i64).and_then(|v|i32::try_from(v).ok())
        .ok_or_else(|| format!("RuneData.CreateFromLegacy: original Int32 {field} missing/invalid"))
}

/// Intended only for the loader's existing unsupported legacy-Rune branch.
/// Do not place this strict subset in front of already implemented classes.
/// Err means a required source/Host is unavailable; Registered means retain
/// the original class's pending implementation refusal; Unregistered means
/// the native factory produces no Rune. This method has no battle mutation.
pub(crate) fn admit_legacy(raw: &Value) -> Result<Admission, String> {
    if !raw.is_object() {
        return Err("RuneData.CreateFromLegacy: original legacy object missing/invalid".into());
    }
    let key = raw.get("key").and_then(Value::as_str)
        .ok_or("RuneData.CreateFromLegacy: original key missing/null/invalid")?;
    // These are native Int32 enum fields, copied without inventing default
    // ProfessionCategory/BuildableType values. difficulty is consumed by the
    // earlier BattleController.CheckValidForDifficulty, not recomputed here.
    required_i32(raw,"difficultyMask")?;
    required_i32(raw,"professionMask")?;
    required_i32(raw,"buildableMask")?;
    match raw.get("blackboard") {
        Some(Value::Null) => {},
        Some(Value::Array(rows)) if rows.is_empty() => {},
        Some(Value::Array(_)) => return Err("RuneData.CreateFromLegacy: nonempty Blackboard requires original mask/filter/clone shared Host before registry lookup".into()),
        _ => return Err("RuneData.CreateFromLegacy: original Blackboard missing/invalid".into()),
    }
    // Lookup follows admission: an unknown key cannot hide invalid legacy
    // input or an unimplemented shared initialization path.
    let key = fixed_key(key)?;
    match registry()?.entries.get(key) {
        Some(entry) => Ok(Admission::Registered {native_class:entry.native_class.as_str(),origin:entry.origin}),
        None => Ok(Admission::Unregistered),
    }
}

/// Keep registered sources owned by their existing class Hosts; only the
/// proven unregistered legacy branch can disappear from the runtime queue.
/// The returned view is used by every Level Rune consumer, so unknown
/// char_/enemy_ prefixes cannot bypass the same native factory admission.
/// Original input rows/files are never rewritten.
pub(crate) fn prepare_sources(rows: &[Value], difficulty: i64,
    refusals: &mut Vec<(crate::backend::Mech,String)>) -> Vec<Value> {
    let mut out=Vec::new();
    for raw in rows {
        // The controller's difficulty gate precedes CreateLegacyRune. Leave
        // inactive sources untouched for existing per-consumer filtering.
        if raw["difficultyMask"].as_i64().is_some_and(|m|m&difficulty==0) {
            out.push(raw.clone());continue;
        }
        // This exact captured-key probe only preserves existing registered
        // routes. It does not claim to initialize or admit their RuneData.
        let known=raw["key"].as_str().map(|key|registry().map(|r|r.entries.contains_key(key))).transpose();
        let result=match known {
            Ok(Some(true))=>{
                let mut row=raw.clone();
                match raw["key"].as_str().map(host_spelling).transpose() {
                    Ok(Some(Some(host)))=>{row["key"]=Value::String(host.into());row["$legacyKey"]=raw["key"].clone();}
                    Ok(_)=>{},
                    Err(reason)=>{refusals.push((crate::backend::Mech::RuneOther,format!("native legacy Rune factory: {reason}")));continue;}
                }
                out.push(row);continue;
            }
            Err(reason)=>Err(reason),
            _=>admit_legacy(raw),
        };
        match result {
            Ok(Admission::Unregistered)=>{},
            Ok(Admission::Registered{..})=>out.push(raw.clone()),
            Err(reason)=>refusals.push((crate::backend::Mech::RuneOther,
                format!("native legacy Rune factory: {reason}"))),
        }
    }
    out
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;

    fn legacy(key:&str)->Value {
        json!({"key":key,"difficultyMask":1,"professionMask":1023,"buildableMask":3,"blackboard":[]})
    }

    #[test]
    fn only_proven_factory_misses_leave_all_consumers_and_registered_refusals_remain_owned() {
        let mut registered=legacy("env_system_new");
        registered["blackboard"]=json!([{"key":"key","value":0,"valueStr":"original_manager"}]);
        let mut unknown_nonempty=legacy("char_unknown_source");
        unknown_nonempty["blackboard"]=json!([{"key":"x","value":1,"valueStr":null}]);
        let mut inactive=legacy("inactive_unknown_source");inactive["difficultyMask"]=json!(2);
        let mut refused=Vec::new();
        let out=prepare_sources(&[legacy("unknown_empty_source"),legacy("enemy_unknown_source"),
            registered.clone(),unknown_nonempty,inactive.clone()],1,&mut refused);
        assert_eq!(out,vec![registered,inactive]);
        assert_eq!(refused.len(),1);
        assert_eq!(refused[0].0,crate::backend::Mech::RuneOther);
        assert!(refused[0].1.contains("nonempty Blackboard"));
    }

    #[test]
    fn actual_level_loader_omits_unregistered_row_but_preserves_registered_missing_hosts() {
        let data=crate::c10e_tests::data().expect("actual gamedata required");
        let snap=crate::c10e_tests::snap("rogue_2","ro2_b_6",&json!("Obt/Roguelike/RO2/level_rogue2_b-6"));
        let level=crate::data::Level::load(data,&snap).unwrap();
        assert!(level.load_refusals.iter().all(|(m,why)|*m!=crate::backend::Mech::RuneOther||!why.contains("default_key")),"{:?}",level.load_refusals);
        let snap=crate::c10e_tests::snap("rogue_6","ro6_n_3_1",&json!("Obt/Roguelike/RO6/level_rogue6_3-1"));
        let level=crate::data::Level::load(data,&snap).unwrap();
        assert!(level.load_refusals.iter().any(|(m,why)|*m==crate::backend::Mech::RuneOther&&why=="env_system_new"),"registered pending class must retain its own refusal: {:?}",level.load_refusals);
        assert!(!level.global_env_runes.is_empty());
    }

    #[test]
    fn all_102_original_class_mappings_and_known_extension_remain_pending() {
        let input:Input=serde_json::from_str(crate::rule_data_str!("rune_builtin_registry.json")).unwrap();
        let mut classes=BTreeSet::new();
        for entry in &input.registrations {
            classes.insert(entry.native_class.as_str());
            assert_eq!(admit_legacy(&legacy(&entry.key)).unwrap(),
                Admission::Registered {native_class:registry().unwrap().entries[&entry.key].native_class.as_str(),origin:Origin::Builtin});
            let Admission::Registered {native_class,..}=admit_legacy(&legacy(&entry.key)).unwrap() else {panic!("registered Rune disappeared")};
            assert_eq!(native_class,entry.native_class,"retain each original class, never replace all registered keys by base Rune");
        }
        assert_eq!(input.registrations.len(),102);assert_eq!(classes.len(),83);
        for entry in input.external_extensions {
            let Admission::Registered {native_class,origin}=admit_legacy(&legacy(&entry.key)).unwrap() else {panic!("known extension was incorrectly filtered")};
            assert_eq!(origin,Origin::SandboxExtension);assert_eq!(native_class,entry.native_class);
        }
        let Admission::Registered {native_class,..}=admit_legacy(&legacy("cbuff_initial_cost")).unwrap() else {panic!("original alias missing")};
        assert_eq!(native_class,"Torappu.Battle.Runes.Internal.LInitCostAdd");
        assert_eq!(admit_legacy(&legacy("global_initial_cost_add")).unwrap(),admit_legacy(&legacy("cbuff_initial_cost")).unwrap());
    }

    #[test]
    fn both_spellings_of_one_native_class_share_its_host() {
        assert_eq!(host_spelling("ebuff_attribute").unwrap(),Some("enemy_attribute_mul"));
        assert_eq!(host_spelling("cbuff_attribute").unwrap(),Some("char_attribute_mul"));
        assert_eq!(host_spelling("enemy_attribute_mul").unwrap(),None);
        assert_eq!(host_spelling("cbuff_max_cost").unwrap(),None,"single-spelling class keeps its own key");
        let input:Input=serde_json::from_str(crate::rule_data_str!("rune_builtin_registry.json")).unwrap();
        let routed=input.registrations.iter().filter(|e|host_spelling(&e.key).unwrap().is_some()).count();
        assert_eq!(routed,19);
        for e in &input.registrations {
            if let Some(host)=host_spelling(&e.key).unwrap() {
                assert_eq!(registry().unwrap().entries[host].native_class,e.native_class);
            }
        }
    }

    #[test]
    // TEXT ro1_e_3_4 (level_rogue1_3-5 FOUR_STAR) ebuff_attribute atk1.05/def1.0/max_hp1.3:
    // EAttribuesMul.DoPreprocessEnemy d74530 -> ApplyChangesToAttributesMul on every enemy.
    fn ebuff_attribute_multiplies_every_enemy_like_enemy_attribute_mul() {
        let data=crate::c10e_tests::data().expect("actual gamedata required");
        let mut snap=crate::c10e_tests::snap("rogue_1","ro1_e_3_4",&json!("Obt/Roguelike/RO1/level_rogue1_3-5"));
        let normal=crate::data::Level::load(data,&snap).unwrap();
        snap.difficulty="FOUR_STAR".into();
        let elite=crate::data::Level::load(data,&snap).unwrap();
        assert!(!elite.load_refusals.iter().any(|(m,w)|*m==crate::backend::Mech::RuneOther&&w.contains("attribute")),"{:?}",elite.load_refusals);
        assert_eq!(normal.enemies.len(),elite.enemies.len());
        assert!(!elite.enemies.is_empty());
        for (n,e) in normal.enemies.iter().zip(&elite.enemies) {
            assert_eq!(n.key,e.key);
            let mul=|field:&str,v,m:f64|crate::attributes_data::rune_change(field,v,crate::fp::Fp::from_data(m),true);
            assert_eq!(e.max_hp,mul("maxHp",n.max_hp,1.3),"{}",e.key);
            assert_eq!(e.atk,mul("atk",n.atk,1.05),"{}",e.key);
            assert_eq!(e.def,mul("def",n.def,1.0),"{}",e.key);
            assert!(e.max_hp>n.max_hp,"{}",e.key);
        }
    }

    #[test]
    fn missing_or_bad_legacy_source_is_rejected_before_a_possible_miss() {
        for field in ["key","difficultyMask","professionMask","buildableMask","blackboard"] {
            let mut raw=legacy("unregistered_source_probe");raw.as_object_mut().unwrap().remove(field);
            assert!(admit_legacy(&raw).is_err(),"missing {field}");
        }
        for (field,value) in [("key",Value::Null),("key",json!(17)),("professionMask",Value::Null),
            ("professionMask",json!(1.5)),("professionMask",json!(2147483648_i64)),
            ("buildableMask",json!("ALL")),("blackboard",json!({})),("blackboard",json!(""))] {
            let mut raw=legacy("unregistered_source_probe");raw[field]=value;
            assert!(admit_legacy(&raw).is_err(),"bad {field} must not become native factory null");
        }
        assert!(admit_legacy(&Value::Null).is_err());
    }

    #[test]
    fn nonempty_boards_need_original_initialization_even_when_a_key_is_unknown() {
        for key in ["unregistered_source_probe","cbuff_initial_cost"] {
            let mut raw=legacy(key);raw["blackboard"]=json!([{"key":"profession","value":0,"valueStr":"WARRIOR"}]);
            assert!(admit_legacy(&raw).unwrap_err().contains("mask/filter/clone shared Host"));
        }
    }

    #[test]
    fn culture_unknown_keys_do_not_acquire_ascii_or_unicode_fallbacks() {
        for key in ["CBUFF_INITIAL_COST","Initial","İnitial","enemy_生命","bad\nkey"] {
            assert!(admit_legacy(&legacy(key)).unwrap_err().contains("current-culture Host"));
        }
        for key in ["unregistered_source_probe","", " cbuff_initial_cost"] {
            assert_eq!(admit_legacy(&legacy(key)).unwrap(),Admission::Unregistered,"known miss produces no initialized Rune");
            let mut null=legacy(key);null["blackboard"]=Value::Null;
            assert_eq!(admit_legacy(&null).unwrap(),Admission::Unregistered,"explicit null is sourced, unlike a missing list field");
        }
    }

    #[test]
    fn actual_ro2_b6_original_empty_row_takes_the_factory_null_branch() {
        let data=crate::c10e_tests::data().expect("actual gamedata required");
        let path=data.level_path("Obt/Roguelike/RO2/level_rogue2_b-6");
        let raw:Value=serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let row=raw["runes"].as_array().unwrap().iter().find(|r|r["key"]=="default_key").expect("original level row");
        assert_eq!(row["difficultyMask"],1);assert_eq!(row["professionMask"],1023);assert_eq!(row["buildableMask"],3);
        assert_eq!(row["blackboard"],json!([]));
        assert_eq!(admit_legacy(row).unwrap(),Admission::Unregistered);
        assert!(registry().unwrap().entries.values().all(|r|!r.native_class.is_empty()));
    }
}
