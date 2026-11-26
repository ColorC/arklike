//! Current81 extra-options tile dispatch and BuildCondition mask sub-branch.
use crate::data::Tile;
use crate::tiles::{TileAsset,TilePlan};
use serde_json::Value;

#[derive(Clone,Debug)]
pub(crate) struct ResetPlan {
    pub original:Tile,
    pub options:bool,
    pub mode:bool,
    pub exclude_keys:Vec<String>,
    pub exclude_once:Vec<crate::world::Uid>,
}

fn flag(v:&Value,name:&str)->Result<bool,String> {
    match (v.as_bool(),v.as_i64()) {
        (Some(b),_)=>Ok(b),(_,Some(0))=>Ok(false),(_,Some(1))=>Ok(true),
        _=>Err(format!("ResetTileWhenCharacterLeave {name}: boolean required")),
    }
}

pub(crate) fn compile(tile:&Tile,a:&TileAsset)->Result<(TilePlan,i64),String> {
    let class=match a.class.as_str(){"DynamicBuffTileWithExtraOptions"=>"DynamicBuffTile","DynamicBuffTileFixedWithExtraOptions"=>"DynamicBuffTileFixed",_=>return Err("extra-options tile class".into())};
    if !a.enabled||a.map_layer!=0 {return Err("extra-options enabled layer-zero subset".into());}
    if a.classes.iter().filter(|c|*c==&a.class).count()!=1||a.classes.iter().any(|c|c!=&a.class&&c!="ResetTileWhenCharacterLeave") {return Err("extra-options unknown root component".into());}
    let mask=a.extra_options["_advancedBuildableMask"].as_i64().filter(|&v|v>=i32::MIN as i64&&v<=u32::MAX as i64).ok_or("extra-options advanced mask int32 field missing")?;
    let mut original=tile.clone();original.advanced_buildable_mask=mask;
    let mut base=a.clone();base.class=class.into();base.classes=vec![class.into()];
    let mut p=crate::tiles::bind(tile,&base)?;p.dynamic=Some(crate::tiles_dynamic::compile(tile,&base)?);
    for b in &a.root_behaviours {
        if b["class"]!="ResetTileWhenCharacterLeave"||p.reset.is_some(){return Err("extra-options unsupported/duplicate Behaviour".into());}
        let f=&b["fields"];if !flag(&f["m_Enabled"],"enabled")?{return Err("disabled reset lifecycle not installed".into());}
        let keys=f["_excludeKeys"].as_array().ok_or("ResetTileWhenCharacterLeave exclude keys array")?.iter().map(|s|s.as_str().map(str::to_string).ok_or("reset exclude key string")).collect::<Result<Vec<_>,_>>()?;
        p.reset=Some(ResetPlan{original:original.clone(),options:flag(&f["_resetTileOptions"],"reset options")?,mode:flag(&f["_resetTileMode"],"reset mode")?,exclude_keys:keys,exclude_once:Vec::new()});
    }
    if a.classes.iter().filter(|c|c.as_str()=="ResetTileWhenCharacterLeave").count()!=usize::from(p.reset.is_some()) {return Err("reset Behaviour source mismatch".into());}
    Ok((p,mask))
}

/// _CheckBuildable: every required tile bit must be in the
/// character mask. 假设： Base Character/Trap asset masks retain
/// their explicitly recorded rule-spec input version; no missing-mask default.
pub(crate) fn allows(id:&str,tile:&Tile)->Result<bool,String> {
    let required=u32::try_from(tile.advanced_buildable_mask).or_else(|_|i32::try_from(tile.advanced_buildable_mask).map(|v|v as u32)).map_err(|_|"tile advanced build mask not int32")?;
    if required==0{return Ok(true);}
    let mask=crate::tiles::build_mask(id).ok_or_else(||format!("{id}: original advanced build mask missing"))? as u32;
    Ok(required&mask==required)
}
