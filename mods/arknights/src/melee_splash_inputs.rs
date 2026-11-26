//! MeleeAttackWithSplashDmg member loading, before the unclosed cast program.
//! Does not replace selector execution, dynamic attackType, or EP factories.
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Object {
    pub class:String,
    pub path:String,
    #[serde(default, rename = "cid", alias = "path_id")]
    pub path_id:i64,
    pub component_ordinal:usize,
    pub fields:Value,
    pub base_fields:Value,
}
#[derive(Deserialize)]
struct Catalog { schema:String, objects:BTreeMap<String,Vec<Object>> }
fn catalog()->&'static Catalog {
    static C:OnceLock<Catalog>=OnceLock::new();
    C.get_or_init(||{
        let c:Catalog=serde_json::from_str(crate::rule_data_str!("melee_splash_inputs.json")).expect("melee splash inputs");
        assert_eq!(c.schema,"ak_game.melee-splash-inputs.v1");c
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inputs {
    pub path_id:i64,
    pub component_ordinal:usize,
    pub splash_atk_scale:f32,
    pub splash_atk_scale_key:Option<String>,
    pub interrupt_spell_if_input_target_dead:bool,
    /// Serialized dependency, not a resolved live TargetSelector instance.
    pub selector_reference:Option<String>,
    /// Inherited settings are retained for the later base ability binder.
    pub base_fields:Value,
    main_buffs:Option<Vec<Value>>,
    splash_buffs:Option<Vec<Value>>,
}
impl Inputs {
    ///  L39: this class always requests dynamic attackType.
    pub fn use_dynamic_attack_type(&self)->bool {true}
    ///  L39 returns field+0x230, independently of splash buffs.
    /// Raw BuffData is retained; BuffDB binding and application are later Hosts.
    pub fn active_buffs_to_main_target(&self)->Option<&[Value]> {self.main_buffs.as_deref()}
    ///  L39 returns field+0x238; null and empty are distinct inputs.
    pub fn active_buffs_to_splash_target(&self)->Option<&[Value]> {self.splash_buffs.as_deref()}
}

pub(crate) fn decode(o:&Object)->Result<Inputs,String> {
    if o.class!="MeleeAttackWithSplashDmg" {return Err("MeleeSplash wrong component class".into());}
    let fields=o.fields.as_object().ok_or("MeleeSplash fields object missing")?;
    let keys=["_splashAtkScale","_splashAtkScaleKey","_interruptSpellIfInputTargetDead",
        "_activeBuffsToMainTarget","_activeBuffsToSplashTarget","_selector"];
    if fields.len()!=keys.len() || keys.iter().any(|k|!fields.contains_key(*k)) {
        return Err("MeleeSplash missing/unknown member input".into());
    }
    //  L72-96 reads the Single field before optional Blackboard/FP
    // MergeScale. Retain the Single, not a guessed resolved attack scale.
    let scale=o.fields["_splashAtkScale"].as_f64().ok_or("MeleeSplash scale is not numeric")? as f32;
    if !scale.is_finite(){return Err("MeleeSplash non-finite Single".into());}
    let key=match &o.fields["_splashAtkScaleKey"] {
        Value::Null=>None,Value::String(s)=>Some(s.clone()),_=>return Err("MeleeSplash scale key is not nullable string".into()),
    };
    //  L42-47 tests the exact field byte, not source/target liveness
    // guessed during compilation. The saved input target is a later Host.
    let interrupt=match &o.fields["_interruptSpellIfInputTargetDead"] {
        Value::Bool(b)=>*b,v if v.as_i64()==Some(0)=>false,v if v.as_i64()==Some(1)=>true,
        _=>return Err("MeleeSplash interrupt field is not bool".into()),
    };
    let list=|k:&str|->Result<Option<Vec<Value>>,String>{
        match &o.fields[k] {
            Value::Null=>Ok(None),Value::Array(a) if a.iter().all(|v|v.is_object()||v.is_null())=>Ok(Some(a.clone())),
            _=>Err(format!("MeleeSplash {k}: nullable BuffData array required")),
        }
    };
    let selector=match &o.fields["_selector"] {
        Value::Null=>None,
        Value::Object(m) if m.len()==1=>Some(m.get("$ref").and_then(Value::as_str)
            .filter(|r|r.rsplit_once('#').is_some_and(|(p,c)|!p.is_empty()&&!c.is_empty()))
            .ok_or("MeleeSplash unresolved serialized selector reference")?.to_string()),
        _=>return Err("MeleeSplash selector reference shape".into()),
    };
    if !o.base_fields.is_object(){return Err("MeleeSplash inherited fields absent".into());}
    Ok(Inputs{path_id:o.path_id,component_ordinal:o.component_ordinal,splash_atk_scale:scale,
        splash_atk_scale_key:key,interrupt_spell_if_input_target_dead:interrupt,selector_reference:selector,
        base_fields:o.base_fields.clone(),main_buffs:list("_activeBuffsToMainTarget")?,splash_buffs:list("_activeBuffsToSplashTarget")?})
}

pub(crate) fn resolve(objects:&[Object],path:&str)->Result<Inputs,String> {
    let mut matches=objects.iter().filter(|o|o.path==path&&o.class=="MeleeAttackWithSplashDmg");
    let o=matches.next().ok_or("MeleeSplash exact source object missing")?;
    if matches.next().is_some(){return Err("MeleeSplash ambiguous same-path object identity".into());}
    decode(o)
}
pub(crate) fn load(prefab:&str,path:&str)->Result<Inputs,String> {
    resolve(catalog().objects.get(prefab).ok_or("MeleeSplash prefab inputs missing")?,path)
}
