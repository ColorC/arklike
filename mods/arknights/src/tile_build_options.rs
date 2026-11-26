//! RewriteTileOptions: dirty=0 build/height and equal-origin restore.
//! Route-changing updates and changed restore/Token callbacks stay refused.
use serde_json::Value;
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq)]
pub struct BuildPatch {
    pub owner_root: bool,
    pub kill_unbuildable: bool,
    pub buildable: Option<i32>,
    pub advanced: Option<i32>,
    pub height: Option<i32>,
    pub passable: Option<i32>,
    pub obstacle_like: Option<bool>,
    pub restore: bool,
}

impl BuildPatch {
    ///  L127-132,157-158: only an explicit obstacle=true request
    /// sets ignoreBlockAnyRoutes; keeping a currently true flag does not.
    pub(crate) fn ignore_block_any_routes(&self)->bool {self.obstacle_like==Some(true)}
}

fn enum_value(v: &Value, kind: &str) -> Result<i32, String> {
    if let Some(n) = v.as_i64() {
        return i32::try_from(n).map_err(|_| format!("RewriteTileOptions {kind}: int32 overflow"));
    }
    static ENUMS: OnceLock<Value> = OnceLock::new();
    static HEIGHT: OnceLock<Value> = OnceLock::new();
    static MOTION: OnceLock<Value> = OnceLock::new();
    let table = if kind=="MotionMask" {
        MOTION.get_or_init(||serde_json::from_str(crate::rule_data_str!("motion_mask.json")).expect("native MotionMask enum"))
    } else if kind=="HeightType" {
        HEIGHT.get_or_init(||serde_json::from_str(crate::rule_data_str!("tile_height_enum.json")).expect("tile height enum"))
    } else { ENUMS.get_or_init(|| serde_json::from_str(crate::rule_data_str!("tile_option_enums.json")).expect("tile option enums")) };
    let member = |name: &str| table["enums"][kind]["members"][name]["value"].as_i64();
    // A6 g9g: FullSerializer fsEnumConverter writes a [Flags] value as its
    // member names joined by "," (Enum.ToString) and reads it back as the OR
    // of those members. Every part must be a proven member; no partial value.
    v.as_str().and_then(|name| if name.contains(',') {
            name.split(',').map(str::trim).try_fold(0i64, |acc, part| member(part).map(|n| acc | n))
        } else { member(name) })
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(|| format!("RewriteTileOptions {kind}: unproven enum {v}"))
}

pub(crate) fn compile(a: &Value, buff_context: bool) -> Result<BuildPatch, String> {
    {}
    let fields = ["$type", "_keepCurrentAdvancedBuildableMask", "_advancedBuildableMask",
        "_keepCurrentPassableMask", "_passableMask", "_keepCurrentBuildableType", "_buildableType",
        "_keepCurrentObstacleLike", "_isObstacleLike", "_keepCurrentHeightType", "_heightType",
        "_keepCurrentOverlapHeight", "_overlapHeight", "_restoreTileOptions",
        "_killLocatedIfNotBuildable", "_useOwnerRootTile", "_useTargetOldTile"];
    for k in a.as_object().ok_or("RewriteTileOptions object required")?.keys() {
        if !fields.contains(&k.as_str()) { return Err(format!("RewriteTileOptions unknown field {k}")); }
    }
    let flag = |key: &str| a[key].as_bool().ok_or_else(|| format!("RewriteTileOptions {key}: explicit bool required"));
    let snapshots=true;
    //  L69-117,173-188: context/kill are independent of restore.
    for key in ["_useTargetOldTile"] {
        if flag(key)? { return Err(format!("RewriteTileOptions {key}: native restore/kill/oldTile Host required")); }
    }
    let owner_root = flag("_useOwnerRootTile")?;
    if owner_root && !buff_context { return Err("RewriteTileOptions owner root requires Buff context".into()); }
    //  L125,168-171: restoring bypasses all replacement fields.
    if flag("_restoreTileOptions")? {
        {}
        return Ok(BuildPatch { owner_root, kill_unbuildable:flag("_killLocatedIfNotBuildable")?, buildable:None, advanced:None, height:None, passable:None, obstacle_like:None, restore:true });
    }
    if !flag("_keepCurrentOverlapHeight")? {return Err("RewriteTileOptions _keepCurrentOverlapHeight: Token Host required".into());}
    let keep_passable=flag("_keepCurrentPassableMask")?;
    let keep_obstacle=flag("_keepCurrentObstacleLike")?;
    let zero_dirty=true;
    for (key,keep) in [("_keepCurrentPassableMask",keep_passable),("_keepCurrentObstacleLike",keep_obstacle)] {
        {}
    }
    //  L127-141: keep=true never reads the replacement field.
    let passable=if keep_passable {None}else{Some(enum_value(&a["_passableMask"],"MotionMask")?)};
    let obstacle_like=if keep_obstacle {None}else{Some(flag("_isObstacleLike")?)};
    let height=if flag("_keepCurrentHeightType")? {None} else {
        {}
        Some(enum_value(&a["_heightType"],"HeightType")?)
    };
    //  L134-139: ignored field values are never read by the source.
    let buildable = if flag("_keepCurrentBuildableType")? { None } else { Some(enum_value(&a["_buildableType"], "BuildableType")?) };
    let advanced = if flag("_keepCurrentAdvancedBuildableMask")? { None } else { Some(enum_value(&a["_advancedBuildableMask"], "AdvancedBuildableMask")?) };
    Ok(BuildPatch { owner_root, kill_unbuildable:flag("_killLocatedIfNotBuildable")?, buildable, advanced, height, passable, obstacle_like, restore:false })
}

pub(crate) fn apply(tile: &mut crate::data::Tile, patch: &BuildPatch, snapshots: bool, zero_dirty:bool) -> Result<(), String> {
    let asset = crate::tiles::asset(&tile.key).ok_or_else(|| format!("RewriteTileOptions {}: unknown Tile subclass", tile.key))?;
    if asset.map_layer != 0 || asset.class == "WordTile" {
        return Err(format!("RewriteTileOptions {}: layer/moveCost Host unresolved (WordTile060114c8)", tile.key));
    }
    if !patch.restore && (patch.passable.is_some() || patch.obstacle_like.is_some()) {
        if !zero_dirty || !snapshots {return Err("RewriteTileOptions zero-dirty/Options Host disabled by 已删除的旧路径".into());}
        let mut options=crate::tile_options::current(tile)?;
        if let Some(v)=patch.buildable {options.buildable=v;}
        if let Some(v)=patch.advanced {options.advanced=v;}
        if let Some(v)=patch.passable {options.passable=v;}
        if let Some(v)=patch.obstacle_like {options.obstacle_like=v;}
        if let Some(v)=patch.height {options.height=v;options.force_height=true;}
        return crate::tile_options::rewrite_zero_dirty_routes(tile,options,patch.ignore_block_any_routes());
    }
    if patch.restore || patch.height.is_some() {
        if !snapshots {return Err("RewriteTileOptions Options/height Host disabled by 旧路径-ds2 16777216".into());}
        if patch.restore {return crate::enemy_passive_templates::restore_build_masks(tile);}
        let mut options=crate::tile_options::current(tile)?;
        if let Some(v)=patch.buildable {options.buildable=v;}
        if let Some(v)=patch.advanced {options.advanced=v;}
        //  L143-145 writes both the value and forceSetHeightType.
        options.height=patch.height.unwrap();options.force_height=true;
        return crate::tile_options::rewrite_unchanged_routes(tile,options);
    }
    //  L52-76: dirty = (oldPass ^ newPass)&3 | (oldCost != newCost).
    // +0x240 -> slot16 -> get_moveCost (virtual-dispatch): Tile L40-44
    // only reads obstacleLike; HoleTile L37 is constant. WordTile
    // is the remaining override, refused above. Thus dirty is exactly 0.
    //  L49-75 writes the unchanged IsPassable values; M1's passable
    // consumers read this same tile storage (get_passableMask L39
    // is a direct +0x94 read). No route/pathfinder changes.
    //  L64-68 calls CheckAllRoutesReachable only when dirty != 0;
    // this contract cannot enter that branch, including during batching.
    if let Some(v) = patch.buildable { tile.buildable = i64::from(v); }
    if let Some(v) = patch.advanced { tile.advanced_buildable_mask = i64::from(v); }
    Ok(())
}

///  L125-158 ->. Feed the actual keep-passable argument;
/// the native node always supplies keep-buildable=false. This return value
/// preserves ordinary false separately from a missing-host refusal.
pub(crate) fn apply_transaction(tile:&mut crate::data::Tile,patch:&BuildPatch,snapshots:bool,
    zero_dirty:bool)->Result<bool,String> {
    apply_transaction_host(tile,patch,snapshots,zero_dirty,None)
}

pub(crate) fn apply_transaction_with_map(tile:&mut crate::data::Tile,patch:&BuildPatch,snapshots:bool,
    zero_dirty:bool,maps:&mut crate::map_passability::Maps,cell:crate::data::Cell)->Result<bool,String> {
    apply_transaction_host(tile,patch,snapshots,zero_dirty,Some((maps,cell)))
}

fn apply_transaction_host(tile:&mut crate::data::Tile,patch:&BuildPatch,snapshots:bool,
    zero_dirty:bool,maps:Option<(&mut crate::map_passability::Maps,crate::data::Cell)>)->Result<bool,String> {

    if !snapshots || patch.restore {return apply(tile,patch,snapshots,zero_dirty).map(|()|true);}
    let asset=crate::tiles::asset(&tile.key).ok_or_else(||format!("RewriteTileOptions {}: unknown Tile subclass",tile.key))?;
    if asset.map_layer!=0 || asset.class=="WordTile" {
        return Err(format!("RewriteTileOptions {}: layer/moveCost Host unresolved (WordTile060114c8)",tile.key));
    }
    if (patch.passable.is_some() || patch.obstacle_like.is_some()) && !zero_dirty {
        return Err("RewriteTileOptions zero-dirty/Options Host disabled by 已删除的旧路径".into());
    }
    let mut options=crate::tile_options::current(tile)?; //  L126.
    if let Some(v)=patch.buildable {options.buildable=v;}
    if let Some(v)=patch.advanced {options.advanced=v;}
    if let Some(v)=patch.passable {options.passable=v;}
    if let Some(v)=patch.obstacle_like {options.obstacle_like=v;}
    if let Some(v)=patch.height {options.height=v;options.force_height=true;}
    if let Some((maps,cell))=maps {
        crate::tile_options::try_update_zero_dirty_with_map(tile,options,patch.passable.is_none(),
            patch.ignore_block_any_routes(),false,maps,cell)
    }else{
        crate::tile_options::try_update_zero_dirty(tile,options,patch.passable.is_none(),
            patch.ignore_block_any_routes(),false)
    }
}
