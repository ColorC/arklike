//! Current81 Tile.RewriteOptions / TryUpdateOptions ordinary control flow.
//! The Map callbacks are fallible dependencies, not fabricated empty routes.
use crate::tile_options::Options;

/// Unknown is useful only for a source-proven observationally inert branch.
/// It never means that native batching is false. See motion_mask.json for
///  (pure +108 read) and (dirty-mask OR, including zero).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Batching { Known(bool), Unknown }

pub(crate) trait Host {
    fn passable(&mut self)->Result<i32,String>;
    fn buildable(&mut self)->Result<i32,String>;
    fn height(&mut self)->Result<i32,String>;
    fn move_cost(&mut self)->Result<i32,String>;
    /// Direct copy of all six current fields, with no force-height rule.
    fn write_current(&mut self,options:Options)->Result<(),String>;
    fn origin(&mut self)->Result<Options,String>;
    fn update_passable_map(&mut self)->Result<(),String>;
    fn batching(&mut self)->Result<Batching,String>;
    fn accumulate_dirty(&mut self,dirty:i32)->Result<(),String>;
    fn update_routes(&mut self,motion:i32)->Result<(),String>;
    fn check_all_routes_reachable(&mut self,avoid_obstacle_like:bool)->Result<bool,String>;
}

fn update_dirty(h:&mut impl Host,dirty:i32)->Result<(),String> {
    //  L79-95: WALK then FLY, or AccumulateDirtyRoutes even for 0.
    match h.batching()? {
        Batching::Known(true)=>h.accumulate_dirty(dirty),
        Batching::Known(false)=> {
            for motion in 0..2 {if dirty&(1<<motion)!=0 {h.update_routes(motion)?;}}
            Ok(())
        }
        // Both ordinary branches preserve every Map field for dirty0:
        // no UpdateRoutes call, or m_dirtyRoutes |= 0. This is a quotient
        // of two proven pure branches, never a chosen batching value.
        Batching::Unknown if dirty==0=>Ok(()),
        Batching::Unknown=>Err("Tile.RewriteOptions native Map batching/route dispatch Host unresolved".into()),
    }
}

///  L52-95. Preserve actual writes before any later Host failure.
/// In particular new moveCost and UpdatePassableMap happen AFTER the copy;
/// callers admitting only a subset must preflight before invoking this core.
pub(crate) fn rewrite(h:&mut impl Host,mut options:Options)->Result<i32,String> {
    let new_pass=options.passable;
    let old_pass=h.passable()?; // L52-53, before the first virtual call.
    // +240 -> slot16 -> Tile/HoleTile/WordTile.get_moveCost (virtual-dispatch).
    let old_cost=h.move_cost()?;
    // L59-65: old height is captured AFTER that first virtual call. A
    // callback changing the current state must not use an earlier snapshot.
    let old_height=h.height()?;
    if !options.force_height {options.height=old_height;}
    h.write_current(options)?;
    let new_cost=h.move_cost()?;
    h.update_passable_map()?;
    let dirty=crate::tile_options::route_dirty(old_pass,new_pass,old_cost,new_cost);
    update_dirty(h,dirty)?;
    Ok(dirty)
}

///  L46-84. False means an ordinary unreachable-route result;
/// Err means a missing/failing Host. They are not interchangeable.
pub(crate) fn try_update(h:&mut impl Host,mut options:Options,keep_passable:bool,
    ignore_block_any_routes:bool,keep_buildable:bool)->Result<bool,String> {
    if keep_passable {options.passable=h.passable()?;}
    if keep_buildable {options.buildable=h.buildable()?;}
    let dirty=rewrite(h,options)?;
    // L57-65: this getter is read AGAIN, including dirty0/ignore=true.
    // A batch transition during a route callback affects this second read.
    let batching=h.batching()?;
    if dirty==0 || ignore_block_any_routes || batching==Batching::Known(true) {return Ok(true);}
    if batching==Batching::Unknown {
        return Err("Tile.TryUpdateOptions native Map batching/reachability Host unresolved".into());
    }
    if h.check_all_routes_reachable(true)? {return Ok(true);}
    // L69-84: copy ORIGIN, not previous current and not RewriteOptions.

    let origin=h.origin()?;
    h.write_current(origin)?;
    for motion in 0..2 {if dirty&(1<<motion)!=0 {h.update_routes(motion)?;}}
    // The failed-candidate passability map existed during its route updates;
    // the origin passability map is refreshed only after both route calls.
    h.update_passable_map()?;
    Ok(false)
}
