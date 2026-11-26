//! Native Tile.isObstacleLike used by Route.Node ray/smoothing queries.
//! Current81 was recovered from existing static bytes, not inferred
//! from its name, passable mask or TileKind. Full proof: tile_obstacle.json.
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
    DATA.get_or_init(||serde_json::from_str(crate::rule_data_str!("tile_obstacle.json"))
        .expect("current81 Tile obstacle inheritance"))
}

///  ELF0282ad8c..0282ada0: +240 -> slot16 -> virtual get_moveCost
/// (virtual-dispatch), then CMP W0,#999 / CSET W0,GT. One fallible, signed i32 read.
pub(crate) fn from_move_cost<E>(read:impl FnOnce()->Result<i32,E>)->Result<bool,E> {
    Ok(read()?>999)
}

/// Route.Node L36-50 calls +250 -> slot17 -> isObstacleLike
/// (virtual-dispatch) only for a valid WALK Node; the source kernel keeps that gate.
pub(crate) fn is_obstacle_like(tile:&Tile)->Result<bool,String> {
    let class=&crate::tiles::asset(&tile.key)
        .ok_or_else(||format!("Tile.isObstacleLike {}: asset/class Host missing",tile.key))?.class;
    let token=&catalog().classes.get(class)
        .ok_or_else(||format!("Tile.isObstacleLike {}: current81 getter inheritance missing for {class}",tile.key))?.getter;
    match token.as_str() {
        "base_tile"=>from_move_cost(||crate::tile_path_cost::move_cost(tile)),
        //  L37: HoleTile override is true without a cost/state read.
        "hole_tile"=>Ok(true),
        other=>Err(format!("Tile.isObstacleLike unimplemented original getter {other}")),
    }
}
