//! Tile.Options value fields and the immutable origin snapshot.
//! Route-changing rewrites and changed RestoreOptions remain separate Hosts.
use crate::data::Tile;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub buildable: i32,
    pub passable: i32,
    pub obstacle_like: bool,
    pub advanced: i32,
    pub height: i32,
    pub force_height: bool,
}

/// Tile.get_height 8fc2c0: native float order is dynamic + base + overlap.
/// Store float bits to retain the Options snapshot's exact Eq contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysicalHeight {
    pub base: Option<u32>,
    pub dynamic: Option<u32>,
    pub overlap: u32,
}
impl PhysicalHeight {
    fn seed(height_type:i32)->Self {
        // Map.GetTileHeight 8b4980 without the excluded MapGraphic.
        Self {base:match height_type {0=>Some(0.0f32.to_bits()),1=>Some(0.4f32.to_bits()),_=>None},
            dynamic:Some(0.0f32.to_bits()),overlap:0.0f32.to_bits()}
    }
    pub(crate) fn get(self)->Result<f32,String> {
        let base=f32::from_bits(self.base.ok_or("Tile.height base source missing/invalid")?);
        let dynamic=f32::from_bits(self.dynamic.ok_or("Tile.height dynamic provider Host missing")?);
        let value=dynamic+base+f32::from_bits(self.overlap);
        if !value.is_finite(){return Err("Tile.height nonfinite native height".into());}Ok(value)
    }
    pub(crate) fn overwrite_overlap(&mut self,value:f32)->Result<(),String>{
        if !value.is_finite(){return Err("Tile.height nonfinite overlap input".into());}
        self.overlap=value.to_bits();Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub origin: Options,
    pub physical_height: PhysicalHeight,
    // The other four current fields live in Tile, shared with all consumers.
    pub obstacle_like: bool,
    pub force_height: bool,
    pub initialized: bool,
}

impl State {
    /// Tile.Init L82-110: explicit TileData fields, obstacle=false,
    /// forceHeight=true. TileData.ctor L25-26 initializes omitted
    /// buildable/passable/advanced to 3/3/1. Height still needs explicit input.
    /// This seed is finalized after the represented PreprocessTileOptions.
    pub(crate) fn seed(raw: &Value) -> Option<Self> {
        let n = |key: &str| raw[key].as_i64().and_then(|v|i32::try_from(v).ok());
        let with_ctor = |key: &str, default| if raw.get(key).is_none(){Some(default)}else{n(key)};
        let origin = Options { buildable:with_ctor("buildableType",3)?, passable:with_ctor("passableMask",3)?,
            advanced:with_ctor("advancedBuildableMask",1)?, height:n("heightType")?,
            obstacle_like:false, force_height:true };
        Some(Self { origin, physical_height:PhysicalHeight::seed(origin.height), obstacle_like:false, force_height:true, initialized:false })
    }
}

/// EnvActionToSetTileGraphicPos._InitIfNot 771a10 binds a native
/// TileDynamicPositionController provider. Its dictionary/event write Host is
/// not yet implemented. A gameplay height consumer must propagate this gap;
/// an environment's display-only existence must not invent zero displacement.
pub(crate) fn register_unhosted_height_providers(raw:&Value,tiles:&mut [Tile]) {
    if raw["components"].as_array().into_iter().flatten().any(|c|
        c["class"]=="EnvActionToSetTileGraphicPos"&&c["fields"]["m_Enabled"].as_i64()!=Some(0)) {
        for tile in tiles {if let Some(state)=tile.native_options.as_mut(){state.physical_height.dynamic=None;}}
    }
}

pub(crate) fn current(tile: &Tile) -> Result<Options, String> {
    let state = tile.native_options.as_ref().filter(|s|s.initialized)
        .ok_or("Tile.Options native initialization/explicit TileData fields missing")?;
    Ok(Options { buildable:i32::try_from(tile.buildable).map_err(|_|"Tile.Options buildable int32")?,
        passable:i32::try_from(tile.passable_mask).map_err(|_|"Tile.Options passable int32")?,
        advanced:i32::try_from(tile.advanced_buildable_mask).map_err(|_|"Tile.Options advanced int32")?,
        height:i32::try_from(tile.height_type).map_err(|_|"Tile.Options height int32")?,
        obstacle_like:state.obstacle_like, force_height:state.force_height })
}

/// Tile.Init L106-110: +0x2c0 -> slot24 -> PreprocessTileOptions
/// (virtual-dispatch). Base is empty. The only overrides/
/// write advancedMask; the existing tiles::prepare producer must have run.
pub(crate) fn initialize(tile: &mut Tile) {
    let Some(mut state) = tile.native_options else { return };
    // Tile.Init writes obstacleLike before virtual preprocessing.
    // Failed/unhosted preprocessing does not make that known scalar unknown.
    // Keep the seed, but current/restore cannot consume an unfinished origin.
    state.initialized=false;
    // Tile.Init 8f4330 resets m_tokenOverlapHeight before behaviours.
    state.physical_height.overlap=0.0f32.to_bits();
    tile.native_options=Some(state);
    let Some(asset) = crate::tiles::asset(&tile.key).filter(|a|a.map_layer==0) else { return };
    if matches!(asset.class.as_str(),"DynamicBuffTileWithExtraOptions"|"DynamicBuffTileFixedWithExtraOptions") {
        let Some(mask) = asset.extra_options["_advancedBuildableMask"].as_i64() else { return };
        if tile.advanced_buildable_mask != mask { return; }
    }
    state.initialized=true; tile.native_options=Some(state);
    match current(tile) {
        Ok(options)=>tile.native_options.as_mut().unwrap().origin=options,
        Err(_)=>tile.native_options.as_mut().unwrap().initialized=false,
    }
}

///  L64-65: an unforced write preserves the existing height.
/// Only the proven dirty=0 subset is callable until the Map/Route Host is
/// complete. No passability or obstacle write is partially committed.
pub(crate) fn rewrite_unchanged_routes(tile: &mut Tile, mut options: Options) -> Result<(), String> {
    let asset=crate::tiles::asset(&tile.key).ok_or("Tile.RewriteOptions unknown Tile subclass")?;
    if asset.map_layer!=0 || asset.class=="WordTile" {
        return Err("Tile.RewriteOptions layer/moveCost Host unresolved (WordTile060114c8)".into());
    }
    let old=current(tile)?;
    if options.passable!=old.passable || options.obstacle_like!=old.obstacle_like {
        return Err("Tile.RewriteOptions passability/obstacle requires Map.UpdateRoutes and CheckAllRoutesReachable Host".into());
    }
    if !options.force_height { options.height=old.height; }
    // Tile / HoleTile moveCost is independent of height and
    // build fields. The missing WordTile override is rejected above.
    tile.buildable=i64::from(options.buildable);
    tile.advanced_buildable_mask=i64::from(options.advanced);
    tile.height_type=i64::from(options.height);
    let state=tile.native_options.as_mut().unwrap();
    state.force_height=options.force_height;
    Ok(())
}

/// RestoreOptions L63-69: equality bypasses both RewriteOptions and
/// GetTopToken. Changed values need GetTopToken (current81 missing),
/// then Token virtual allow/RefreshTileOptionsViaToken, even on an empty map.
// Only the unchanged-case unit test still uses this pre-g9e guard.
#[cfg(all(test, feature = "repo-tests"))]
pub(crate) fn restore_unchanged(tile: &Tile) -> Result<(), String> {
    let options=current(tile)?;
    if options==tile.native_options.as_ref().unwrap().origin { Ok(()) }
    else { Err("Tile.RestoreOptions changed state: GetTopToken06011440 current body and Token/route Host unresolved".into()) }
}

/// Tile.RestoreOptions 8f82b0 (rule-spec) L46-58 / L59-67: when the six
/// current fields equal origin it returns at once (Ok(false)); otherwise it
/// copies m_originOptions and calls RewriteOptions 8f8460 (Ok(true)). The
/// caller owns the following GetTopToken / RefreshTileOptionsViaToken step.
/// Only the dirty0 RewriteOptions sub-contract is admitted: passability or
/// moveCost changes need Map.UpdateRoutes and refuse BEFORE any write.
pub(crate) fn restore_origin_zero_dirty_with_map(tile:&mut Tile,maps:&mut crate::map_passability::Maps,
    cell:crate::data::Cell)->Result<bool,String> {
    let old=current(tile)?;
    let origin=tile.native_options.as_ref().unwrap().origin;
    if old==origin {return Ok(false);}
    maps.validate_update(cell)?;
    // Same atomic preflight as try_update_zero_dirty_host: evaluate the
    // candidate's moveCost on a clone (8f8460: get_moveCost before/after).
    let old_cost=crate::tile_path_cost::move_cost(tile)?;
    let mut normalized=origin;
    if !normalized.force_height {normalized.height=old.height;}
    let mut candidate=tile.clone();write_options(&mut candidate,normalized);
    let new_cost=crate::tile_path_cost::move_cost(&candidate)?;
    let dirty=route_dirty(old.passable,origin.passable,old_cost,new_cost);
    if dirty!=0 {
        return Err(format!("Tile.RestoreOptions RewriteOptions dirty={dirty}: Map.UpdateRoutes/CheckAllRoutesReachable Host pending"));
    }
    let mut h=ZeroDirtyHost{tile,admitted_passable:old.passable,maps:Some((maps,cell))};
    crate::tile_transaction::rewrite(&mut h,origin)?;
    Ok(true)
}

///  L76: changing cost dirties WALK (bit1), not both motions.
pub(crate) fn route_dirty(old_mask:i32,new_mask:i32,old_cost:i32,new_cost:i32)->i32 {
    ((old_mask^new_mask)&3)|i32::from(old_cost!=new_cost)
}

fn write_options(tile:&mut Tile,options:Options) {
    //  L59-65: write all six current value fields, never origin.
    tile.buildable=i64::from(options.buildable);
    tile.passable_mask=i64::from(options.passable);
    tile.advanced_buildable_mask=i64::from(options.advanced);
    tile.height_type=i64::from(options.height);
    let state=tile.native_options.as_mut().expect("current Options checked");
    state.obstacle_like=options.obstacle_like;
    state.force_height=options.force_height;
}

/// Additional source-proven dirty=0 branch of RewriteOptions and
/// TryUpdateOptions. This is a preflight for an admitted sub-contract:
/// nonzero dirty is refused BEFORE executing the unhosted Map transaction.
pub(crate) fn rewrite_zero_dirty_routes(tile:&mut Tile,mut options:Options,ignore_routes:bool)->Result<(),String> {
    let old=current(tile)?;
    // Supported native cost getters are pure field/constant reads. Evaluate
    // the candidate on a clone to reject an unsupported branch atomically.
    let old_cost=crate::tile_path_cost::move_cost(tile)?;
    if !options.force_height {options.height=old.height;} //  L64-65.
    let mut candidate=tile.clone();write_options(&mut candidate,options);
    let new_cost=crate::tile_path_cost::move_cost(&candidate)?;
    let dirty=route_dirty(old.passable,options.passable,old_cost,new_cost);
    if dirty!=0 {
        return Err(format!("Tile.RewriteOptions dirty={dirty}: Map.UpdateRoutes/CheckAllRoutesReachable/origin 已删除的旧路径 Host pending (ignoreBlockAnyRoutes={ignore_routes})"));
    }
    //  writes IsPassable(0/1); dirty0 proves those represented
    // shared Tile values are unchanged. No stale/unknown container is filled.
    //  L77-95: either no UpdateRoutes bit is set or batch ORs zero
    // ( ELF02806ad4..adc, motion_mask.json). L64-68 skips
    // reachability ONLY because dirty==0, regardless of ignore_routes.
    write_options(tile,options);
    Ok(())
}

/// Admission boundary for the current production Map representation. The
/// full transaction core below is independently usable by a future complete
/// Map Host. This adapter admits only the already-proven dirty0 contract.
pub(crate) fn try_update_zero_dirty(tile:&mut Tile,options:Options,keep_passable:bool,
    ignore_routes:bool,keep_buildable:bool)->Result<bool,String> {
    try_update_zero_dirty_host(tile,options,keep_passable,ignore_routes,keep_buildable,None)
}

pub(crate) fn try_update_zero_dirty_with_map(tile:&mut Tile,options:Options,keep_passable:bool,
    ignore_routes:bool,keep_buildable:bool,maps:&mut crate::map_passability::Maps,cell:crate::data::Cell)->Result<bool,String> {
    try_update_zero_dirty_host(tile,options,keep_passable,ignore_routes,keep_buildable,Some((maps,cell)))
}

fn try_update_zero_dirty_host(tile:&mut Tile,mut options:Options,keep_passable:bool,
    ignore_routes:bool,keep_buildable:bool,maps:Option<(&mut crate::map_passability::Maps,crate::data::Cell)>)->Result<bool,String> {
    let old=current(tile)?;
    // Admission validation remains before any actual Tile/Map write.
    if let Some((maps,cell))=maps.as_ref(){maps.validate_update(*cell)?;}
    if keep_passable {options.passable=old.passable;}
    if keep_buildable {options.buildable=old.buildable;}
    let old_cost=crate::tile_path_cost::move_cost(tile)?;
    let mut candidate=tile.clone();
    let mut normalized=options;
    if !normalized.force_height {normalized.height=old.height;}
    write_options(&mut candidate,normalized);
    let new_cost=crate::tile_path_cost::move_cost(&candidate)?;
    let dirty=route_dirty(old.passable,options.passable,old_cost,new_cost);
    if dirty!=0 {
        return Err(format!("Tile.RewriteOptions dirty={dirty}: Map.UpdateRoutes/CheckAllRoutesReachable/origin 已删除的旧路径 Host pending (ignoreBlockAnyRoutes={ignore_routes})"));
    }
    let mut h=ZeroDirtyHost{tile,admitted_passable:old.passable,maps};
    crate::tile_transaction::try_update(&mut h,options,keep_passable,ignore_routes,keep_buildable)
}

struct ZeroDirtyHost<'a> {tile:&'a mut Tile,admitted_passable:i32,
    maps:Option<(&'a mut crate::map_passability::Maps,crate::data::Cell)>}
impl crate::tile_transaction::Host for ZeroDirtyHost<'_> {
    fn passable(&mut self)->Result<i32,String>{Ok(current(self.tile)?.passable)}
    fn buildable(&mut self)->Result<i32,String>{Ok(current(self.tile)?.buildable)}
    fn height(&mut self)->Result<i32,String>{Ok(current(self.tile)?.height)}
    fn move_cost(&mut self)->Result<i32,String>{crate::tile_path_cost::move_cost(self.tile)}
    fn write_current(&mut self,options:Options)->Result<(),String>{
        current(self.tile)?;write_options(self.tile,options);Ok(())
    }
    fn origin(&mut self)->Result<Options,String>{
        current(self.tile)?;Ok(self.tile.native_options.as_ref().unwrap().origin)
    }
    fn update_passable_map(&mut self)->Result<(),String>{
        let mask=current(self.tile)?.passable;
        if let Some((maps,cell))=self.maps.as_mut(){return maps.update(*cell,mask);}
        //  L49-75 / L40-41 write the SAME two represented
        // passability values under this admission proof. No absent plane or
        // container is filled. A real changed map must use a complete Host.
        if (current(self.tile)?.passable^self.admitted_passable)&3==0 {Ok(())}
        else {Err("Map.UpdatePassableMap changed planes Host unresolved".into())}
    }
    fn batching(&mut self)->Result<crate::tile_transaction::Batching,String>{
        //  ordinary getter is a pure +108 read. Its value is not
        // reconstructed by M1; the core may quotient it ONLY for dirty0.
        Ok(crate::tile_transaction::Batching::Unknown)
    }
    fn accumulate_dirty(&mut self,dirty:i32)->Result<(),String>{
        if dirty==0 {Ok(())}else{Err("Map.AccumulateDirtyRoutes nonzero Host unresolved".into())}
    }
    fn update_routes(&mut self,_:i32)->Result<(),String>{Err("Map.UpdateRoutes full five-container Host unresolved".into())}
    fn check_all_routes_reachable(&mut self,_:bool)->Result<bool,String>{
        Err("Map.CheckAllRoutesReachable full three-container Host unresolved".into())
    }
}
