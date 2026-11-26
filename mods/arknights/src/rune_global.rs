//! PC91 RuneData -> LGlobalBuffNew producer and source callbacks.
//! InitIfNot25733f0 sets its latch before masks/filters; CreateFromLegacy
//! 2573240 uses the constructed Selector and the original legacy masks.
//! LGlobalBuffNew d78be0/d79080 copies the board and retains the Rune source.
use serde_json::{json,Value};
use std::sync::OnceLock;

/// Blackboard calls String.Compare(a,b,CurrentCultureIgnoreCase): PC91
/// _TryGetNumber2379d90 ->60133c0 ->60136b0 case1. Printable ASCII equality
/// is culture independent except a folded I/i; other domains require a Host.
/// This is an explicit bounded comparison Host, not the unknown predicate's
/// fallback. Exact text remains reflexive for every transported string.
pub(crate) fn compare_key(a:&str,b:&str)->Result<bool,String> {
    if a==b{return Ok(true);}
    if !a.is_ascii() || !b.is_ascii() || a.bytes().chain(b.bytes()).any(|c|c.is_ascii_control()) {
        return Err("Rune Blackboard culture comparison outside printable ASCII Host".into());
    }
    let same=a.eq_ignore_ascii_case(b);
    if same && a.bytes().zip(b.bytes()).any(|(x,y)|x!=y && x.eq_ignore_ascii_case(&b'i')) {
        return Err("Rune Blackboard I/i culture comparison Host unresolved".into());
    }
    Ok(same)
}

fn enums()->&'static Value {
    static E:OnceLock<Value>=OnceLock::new();
    E.get_or_init(||serde_json::from_str(crate::rule_data_str!("rune_selector_enums.json")).expect("PC91 Rune enums"))
}

/// Enum.TryParse ignoreCase uses enum names, not localized game text. Misc's
/// mask overload4742750 splits '|'/RemoveEmptyEntries and ORs only successful
/// parses: an unknown token is skipped, not an unknown engine dependency.
fn try_enum(name:&str,text:&str)->Result<Option<u32>,String> {
    if !text.is_ascii(){return Err("Rune enum non-ASCII name parsing Host unresolved".into());}
    let text=text.trim();
    let e=&enums()["enums"][name];
    let max=if e["underlying"]=="System.Byte" {u8::MAX as i64} else {i32::MAX as i64};
    if let Ok(value)=text.parse::<i64>() {
        // Convert.ToUInt32 in the shared mask body may throw for a negative
        // boxed enum. Keep that conversion outside this admitted domain.
        if value<0{return Err("Rune enum negative boxed conversion Host unresolved".into());}
        return Ok((value<=max).then_some(value as u32));
    }
    let members=e["members"].as_object().ok_or("Rune enum metadata missing")?;
    let mut result=0;
    for part in text.split(',') {
        let part=part.trim();
        let Some((_,row))=members.iter().find(|(key,_)|key.eq_ignore_ascii_case(part)) else {return Ok(None)};
        let value=row["value"].as_u64().and_then(|v|u32::try_from(v).ok()).ok_or("Rune enum value missing")?;
        result|=value;
    }
    Ok(Some(result))
}

fn mask(name:&str,text:&str)->Result<u32,String> {
    let mut result=0;
    for part in text.split('|').filter(|s|!s.is_empty()) {
        if let Some(value)=try_enum(name,part)? {result|=value;}
    }
    Ok(result)
}

#[derive(Clone,Debug)]
pub(crate) struct Selector {
    pub profession:u32,
    pub buildable:u32,
    pub player_side:u8,
    pub side:u32,
    pub filters:crate::rune_filters::Filters,
}

#[derive(Clone,Debug)]
pub(crate) struct Data {
    pub key:String,
    pub board:Option<Vec<Value>>,
    pub selector:Selector,
    initialized:bool,
}

impl Data {
    pub fn from_legacy(raw:&Value)->Result<Self,String> {
        let obj=raw.as_object().ok_or("Legacy RuneData object missing")?;
        for key in obj.keys() {
            if !matches!(key.as_str(),"difficultyMask"|"key"|"professionMask"|"buildableMask"|"blackboard") {
                return Err(format!("Legacy RuneData unknown serialized field {key}"));
            }
        }
        let number=|key:&str|raw[key].as_u64().and_then(|v|u32::try_from(v).ok())
            .ok_or_else(||format!("Legacy RuneData {key} uint32 source missing"));
        let board=match raw.get("blackboard") {
            Some(Value::Array(rows))=>Some(rows.clone()),Some(Value::Null)=>None,
            _=>return Err("Legacy RuneData blackboard transport missing".into()),
        };
        // Selector ctor: profession1023/buildable3/side7/height3, zero player
        // mask; CreateFromLegacy overwrites profession/buildable before Init.
        let mut data=Self {key:raw["key"].as_str().ok_or("RuneData key string missing")?.into(),board,
            selector:Selector{profession:number("professionMask")?,buildable:number("buildableMask")?,
                player_side:0,side:7,filters:Default::default()},initialized:false};
        data.init_if_not()?;
        Ok(data)
    }

    pub fn init_if_not(&mut self)->Result<(),String> {
        if self.initialized{return Ok(());}
        self.initialized=true;
        let board=self.board.as_deref();
        for (key,name) in [("profession","Torappu.ProfessionCategory"),("buildable","Torappu.BuildableType")] {
            if let Some(text)=crate::rune_filters::try_string_with(board,key,&mut compare_key)? {
                let value=mask(name,text)?;
                if key=="profession" {self.selector.profession&=value;} else {self.selector.buildable&=value;}
            }
        }
        if let Some(text)=crate::rune_filters::try_string_with(board,"player_side",&mut compare_key)? {
            if let Some(value)=try_enum("Torappu.PlayerSideMask",text)? {self.selector.player_side=u8::try_from(value).map_err(|_|"Rune player-side byte overflow")?;}
        }
        if let Some(text)=crate::rune_filters::try_string_with(board,"side",&mut compare_key)? {
            self.selector.side=mask("Torappu.Battle.SideType",text)?;
        }
        self.selector.filters.populate_with(board,&mut compare_key)
    }

    /// Rune.VerifySelfd84660: VerifyMapTag, OR over exact map tags. A null
    /// filter or a null MapData accepts; a known empty filter rejects.
    fn verify_self(&self,map:Option<&Value>)->Result<bool,String> {
        let (Some(filter),Some(map))=(self.selector.filters.lists[12].as_ref(),map) else {return Ok(true)};
        let tags=match map.get("tags") {
            Some(Value::Null)=>return Ok(false),
            Some(Value::Array(rows))=>rows,
            _=>return Err("Rune VerifyMapTag MapData.tags transport missing".into()),
        };
        for item in filter {
            if tags.iter().any(|tag|tag.as_str()==Some(item)) {return Ok(true);}
        }
        Ok(false)
    }
}

#[derive(Clone,Debug,PartialEq)]
pub(crate) enum RuntimeChange { Create(Value), Remove(usize) }

#[derive(Clone,Debug)]
pub(crate) struct Rune {
    pub data:Data,
    pub valid:bool,
    pub switchable:bool,
    pub global_data:Option<Value>,
    pub global_id:Option<usize>,
}

impl Rune {
    pub fn create_legacy(raw:&Value,map:Option<&Value>,source:usize)->Result<Self,String> {
        let data=Data::from_legacy(raw)?;
        let valid=data.verify_self(map)?; // CreateRune: only verified Rune queued.
        let mut rune=Self{data,valid,switchable:true,global_data:None,global_id:None};
        if valid {rune.preprocess_finished(source)?;}
        Ok(rune)
    }

    fn preprocess_finished(&mut self,source:usize)->Result<(),String> {
        let board=self.data.board.as_deref().ok_or("LGlobalBuffNew null Blackboard")?;
        let Some(key)=crate::rune_filters::try_string_with(Some(board),"key",&mut compare_key)? else {return Ok(())};
        let effect=crate::rune_filters::try_string_with(Some(board),"effect",&mut compare_key)?;
        let flag=crate::rune_blackboard::try_bool_with(board,"pass_profession_mask_flag",&mut compare_key)?.unwrap_or(false);
        self.global_data=Some(json!({"prefabKey":key,"blackboard":board.to_vec(),
            "overrideCameraEffect":effect,"passProfessionMaskFlag":flag,
            "professionMask":self.data.selector.profession,"playerSideMask":self.data.selector.player_side,
            "useExtraData":false,"extraRuntimeData":null,"source":{"rune":source}}));
        Ok(())
    }

    pub fn on_global_init(&mut self,global:Option<usize>,has_deck_buffs:bool) {
        self.global_id=global;
        self.switchable=global.is_some() && !has_deck_buffs;
    }

    pub fn on_global_removed(&mut self,_global:usize) {
        self.global_id=None;
        self.switchable=true;
    }

    /// SetRuntimeEnabledd83c00 calls its callback only on a real edge and only
    /// while switchable. Callbackd78ee0 uses the same retained GlobalBuffData.
    pub fn set_runtime_enabled(&mut self,enabled:bool)->Option<RuntimeChange> {
        if !self.switchable || self.valid==enabled{return None;}
        self.valid=enabled;
        let data=self.global_data.as_ref()?;
        if self.valid {Some(RuntimeChange::Create(data.clone()))}
        else {self.global_id.map(RuntimeChange::Remove)}
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    fn raw(board:Value)->Value {json!({"key":"env_gbuff_new","difficultyMask":1,
        "professionMask":1023,"buildableMask":3,"blackboard":board})}
    fn pair(key:&str,value:f64,text:Option<&str>)->Value {json!({"key":key,"value":value,"valueStr":text})}

    #[test]
    fn rune_global_all_157_original_caller_inputs_produce_owned_data() {
        let census:Value=serde_json::from_str(crate::rule_data_str!("rune_global_callers.json")).unwrap();
        let rows=census["callers"].as_array().unwrap();assert_eq!(rows.len(),157);
        for (id,row) in rows.iter().enumerate() {
            let map=(!row["map"].is_null()).then_some(&row["map"]);
            let r=Rune::create_legacy(&row["rune"],map,id)
                .unwrap_or_else(|why|panic!("{} #{}: {why}",row["level"],row["index"]));
            assert!(r.valid,"{}",row["level"]);
            let data=r.global_data.unwrap_or_else(||panic!("{}: original prefab key missing",row["level"]));
            assert_eq!(data["blackboard"],row["rune"]["blackboard"]);
            assert_eq!(data["professionMask"],row["rune"]["professionMask"]);
            assert_eq!(data["source"],json!({"rune":id}));
        }
    }

    #[test]
    fn rune_global_producer_preserves_board_masks_and_real_source() {
        let board=json!([pair("key",0.,Some("deploy_damage")),pair("hp_ratio",0.5,None),
            pair("profession",0.,Some("SNIPER|CASTER|not_an_enum")),pair("player_side",0.,Some("SIDE_B")),
            pair("pass_profession_mask_flag",1.,None),pair("effect",0.,Some("authored_camera"))]);
        let mut r=Rune::create_legacy(&raw(board.clone()),None,3).unwrap();
        let data=r.global_data.clone().unwrap();
        assert_eq!(data["blackboard"],board);assert_eq!(data["source"],json!({"rune":3}));
        assert_eq!(data["professionMask"],34);assert_eq!(data["playerSideMask"],4);
        assert_eq!(data["overrideCameraEffect"],"authored_camera");assert_eq!(data["passProfessionMaskFlag"],true);
        let before=r.data.selector.filters.lists.clone();r.data.init_if_not().unwrap();
        assert_eq!(r.data.selector.filters.lists,before,"InitIfNot must not populate twice");
    }

    #[test]
    fn rune_global_source_callbacks_and_switch_edges_follow_original() {
        let mut r=Rune::create_legacy(&raw(json!([pair("key",0.,Some("deploy_damage"))])),None,0).unwrap();
        r.on_global_init(Some(7),false);assert!(r.switchable);
        assert_eq!(r.set_runtime_enabled(true),None);
        assert_eq!(r.set_runtime_enabled(false),Some(RuntimeChange::Remove(7)));
        r.on_global_removed(7);assert_eq!(r.global_id,None);
        assert_eq!(r.set_runtime_enabled(false),None);
        assert!(matches!(r.set_runtime_enabled(true),Some(RuntimeChange::Create(_))));
        r.on_global_init(Some(8),true);assert!(!r.switchable);
        assert_eq!(r.set_runtime_enabled(false),None);assert!(r.valid);
        r.on_global_init(None,false);assert!(!r.switchable);
    }

    #[test]
    fn rune_global_absent_key_map_filter_and_missing_inputs_keep_native_branches() {
        let r=Rune::create_legacy(&raw(json!([])),None,0).unwrap();assert!(r.global_data.is_none());
        assert!(Rune::create_legacy(&raw(Value::Null),None,0).is_err());
        let r=raw(json!([pair("key",0.,Some("deploy_damage")),pair("filter_map_tag",0.,Some("challenge"))]));
        assert!(!Rune::create_legacy(&r,Some(&json!({"tags":[]})),0).unwrap().valid);
        assert!(Rune::create_legacy(&r,Some(&json!({"tags":["challenge"]})),0).unwrap().valid);
        assert!(Rune::create_legacy(&r,Some(&json!({})),0).is_err());
        assert_eq!(mask("Torappu.ProfessionCategory","UNKNOWN").unwrap(),0);
        assert!(mask("Torappu.ProfessionCategory","-1").is_err());
        assert!(compare_key("i","I").is_err());assert!(compare_key("é","e").is_err());
        assert_eq!(compare_key("effect","EFFECT").unwrap(),true);
    }
}
