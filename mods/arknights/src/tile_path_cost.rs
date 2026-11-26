//! Current81 Tile virtual move-cost dispatch for the native pathfinder.
//! The original class hierarchy, not a tile key/kind heuristic, chooses the
//! override. Missing instance state and WordTile's controller remain errors.
use std::collections::BTreeMap;
use std::sync::OnceLock;
use serde::Deserialize;
use crate::data::Tile;

#[derive(Deserialize)]
struct Getter { getter:String }
#[derive(Deserialize)]
struct Catalog { classes:BTreeMap<String,Getter> }
fn catalog()->&'static Catalog {
    static DATA:OnceLock<Catalog>=OnceLock::new();
    DATA.get_or_init(||serde_json::from_str(crate::rule_data_str!("tile_move_cost.json"))
        .expect("current81 Tile move-cost inheritance"))
}

/// +0x240 -> slot16 -> Tile.get_moveCost, HoleTile or
/// WordTile (virtual-dispatch; exact hierarchy in tile_move_cost.json).
pub(crate) fn move_cost(tile:&Tile)->Result<i32,String> {
    let class=&crate::tiles::asset(&tile.key)
        .ok_or_else(||format!("Tile.moveCost {}: asset/class Host missing",tile.key))?.class;
    let token=&catalog().classes.get(class)
        .ok_or_else(||format!("Tile.moveCost {}: current81 getter inheritance missing for {class}",tile.key))?.getter;
    match token.as_str() {
        //  L40-44: reads Options.isObstacleLike at +0x98 directly;
        // neither passability nor height determines this value. Tile.Init
        // 's existing seed supplies this field even before the
        // unrelated build/height Options snapshot is finalized.
        "base_tile"=>{
            let state=tile.native_options.as_ref()
                .ok_or_else(||format!("Tile.moveCost {}: native Options.obstacleLike unknown",tile.key))?;
            Ok(if state.obstacle_like {1000}else{1})
        }
        //  L37: constant, no Options read in this override.
        "hole_tile"=>Ok(1_000_000),
        //  requires the real controller+0x130 Unity-null test;
        // non-null calls its cost query and Max(base,controller). No base
        // cost fallback is licensed by the class or missing controller.
        "word_tile"=>Err(format!("Tile.moveCost {}: WordTile controller+130/query Host unresolved",tile.key)),
        other=>Err(format!("Tile.moveCost unimplemented original getter {other}")),
    }
}
