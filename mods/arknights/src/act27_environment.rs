//! PC rule-spec Act27SideBattleManager, gameplay only.
//!
//! Sources: 79cb40/79cc60/79ce40/79cff0 (lifecycle), 79d410/79db10/
//! 79dcc0 (entities), 79c2a0/79e7b0 (paint), 79f660..7a1768 (GameCity).
//! Literal names are decoded from this client's DLL usage tags and metadata.
//! No effect, material, night renderer, sound, or camera surrogate is stored.
//!
//! The Host is synchronous: Buff callbacks run before publishing tile.side,
//! and city env callbacks run after it. Its methods receive this state so a
//! callback can reenter paint/lifecycle without a second copy of the manager.
//! Missing gameplay Hosts must return Err, never acknowledge a no-op.
use crate::{
    data::Cell,
    event::Side,
    faction_entities::TileEntities,
    faction_tiles::{FactionTile, PaintPolicy, TileSide},
    world::Uid,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub type Blackboard = Vec<(String, f64, Option<String>)>;
pub const KEY: &str = "env_007_act27side";
pub const SCORE_ENV: &str = "env_gamecity_v2_draw_score";

#[derive(Clone, Debug)]
pub struct PaintTile {
    pub index: usize,
    pub cell: Cell,
    pub key: String,
    pub height_type: i32,
    pub buildable_type: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityClass {
    Character,
    Enemy,
    RallyPoint,
    Other,
}

/// Real CLR facts supplied by the shared entity host. profession is already
/// ProfessionCategory, not the ordinal from character_table.
#[derive(Clone, Debug)]
pub struct PaintEntity {
    pub uid: Uid,
    pub root: Option<usize>,
    pub side: Side,
    pub class: EntityClass,
    pub category: i32,
    pub profession: u32,
    pub char_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Ordinary,
    Act27 {
        total_target_tiles: i32,
        finished_tiles: i32,
    },
    GameCity {
        draw: bool,
    },
}
impl Mode {
    pub fn is_city(&self) -> bool {
        matches!(self, Self::GameCity { .. })
    }
    pub fn is_draw(&self) -> bool {
        matches!(self, Self::GameCity { draw: true })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CityEvent {
    pub name: &'static str,
    pub board: Blackboard,
}

/// All methods are required deliberately: an unimplemented gameplay callback
/// cannot silently turn successful. tile_enemies preserves Tile.GetEnemies
/// order; tile_character is Tile.GetCharacter (not every ally on a tile).
pub trait Act27Host {
    fn entity(&self, uid: Uid) -> Result<Option<PaintEntity>, String>;
    fn tile_enemies(&self, tile: usize) -> Vec<Uid>;
    fn tile_character(&self, tile: usize) -> Option<Uid>;
    fn refresh_buffs(
        &mut self,
        state: &mut Act27State,
        uid: Uid,
        tile: usize,
        side: TileSide,
        on_toggle: bool,
        paint_affected: bool,
    ) -> Result<(), String>;
    fn leave_buffs(&mut self, state: &mut Act27State, uid: Uid) -> Result<(), String>;
    /// Card state==3 gate belongs here. Execute CreateCardBuffWithBlackboard
    /// (sourceBuff=null, lifeType=4, isRatio=false, key=null), same board.
    fn stmbot_card_buff(&mut self, state: &mut Act27State, card: usize) -> Result<(), String>;
    /// GetEnvSystemByKey(SCORE_ENV,false,null): absent env is a real no-op;
    /// present env executes Trigger(event), including all its gameplay actions.
    fn city_event(&mut self, state: &mut Act27State, event: CityEvent) -> Result<(), String>;
    /// GameCityGameMode.GetTileScoreAdd; popup/color are intentionally omitted.
    fn city_tile_score(&mut self, state: &mut Act27State, amount: i32) -> Result<(), String>;
    fn act27_finish_game(&mut self, state: &mut Act27State) -> Result<(), String>;
}

#[derive(Clone, Debug)]
pub struct Act27Config {
    pub tick_periodic: i32,
    pub tile_blacklist: BTreeSet<String>,
    pub paint_profession_mask: u32,
    pub paint_cross_exclude: BTreeSet<String>,
    /// Kept as authored BuffData; compile with the shared faction Buff host.
    pub buffs: Vec<Value>,
}

fn strings(v: &Value, key: &str) -> Result<BTreeSet<String>, String> {
    v[key]
        .as_array()
        .ok_or_else(|| format!("Act27 {key} array absent"))?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("Act27 {key} string absent"))
        })
        .collect()
}

/// Class based admission; no stage or asset-key special case.
pub fn from_asset(resource: &Value) -> Result<Option<Act27Config>, String> {
    let Some(components) = resource["components"].as_array() else {
        return Ok(None);
    };
    let managers: Vec<_> = components
        .iter()
        .filter(|c| c["class"] == "Act27SideBattleManager")
        .collect();
    if managers.is_empty() {
        return Ok(None);
    }
    if managers.len() != 1
        || components.len() != 2
        || components
            .iter()
            .filter(|c| c["class"] == "GlobalEnvSystem")
            .count()
            != 1
    {
        return Err("Act27 unsupported component topology".into());
    }
    if components
        .iter()
        .any(|c| c["fields"]["m_Enabled"].as_i64() != Some(1))
    {
        return Err("Act27 disabled component lifecycle".into());
    }
    let global = &components
        .iter()
        .find(|c| c["class"] == "GlobalEnvSystem")
        .unwrap()["fields"];
    if global["_lifeTimeSetting"]["allowAutoLoad"].as_i64() != Some(0)
        || !global["_lifeTimeSetting"]["autoReleaseBehaviour"].is_null()
    {
        return Err("Act27 automatic lifetime Host absent".into());
    }
    let fields = &managers[0]["fields"];
    let buffs = fields["_configs"]
        .as_array()
        .filter(|v| v.len() == 2)
        .ok_or("Act27 requires exactly ALLY/ENEMY mechanism configs")?
        .clone();
    Ok(Some(Act27Config {
        tick_periodic: i32::try_from(
            fields["tickPeriodic"]
                .as_i64()
                .ok_or("Act27 tickPeriodic absent")?,
        )
        .map_err(|_| "Act27 tickPeriodic out of i32")?,
        tile_blacklist: strings(fields, "_tileBlackList")?,
        paint_profession_mask: u32::try_from(
            fields["_paintProfessionMask"]
                .as_i64()
                .ok_or("Act27 profession mask absent")?,
        )
        .map_err(|_| "Act27 profession mask out of u32")?,
        paint_cross_exclude: strings(fields, "_paintCrossExcludeCharIds")?,
        buffs,
    }))
}

fn number(board: &Blackboard, key: &str) -> Option<f64> {
    // Blackboard stores Single, even when the authored JSON number was Double.
    board
        .iter()
        .find(|(k, _, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v, _)| *v as f32 as f64)
}
fn boolean(board: &Blackboard, key: &str) -> bool {
    // TryGetBool23794f0 -> MathUtil.IsZero6945a80: abs(v)<=1e-5f.
    number(board, key).is_some_and(|v| (v as f32).abs() > 1.0e-5_f32 || v.is_nan())
}
fn text<'a>(board: &'a Blackboard, key: &str) -> Option<&'a str> {
    board
        .iter()
        .find(|(k, _, _)| k.eq_ignore_ascii_case(key))
        .and_then(|(_, _, s)| s.as_deref())
}
fn int(board: &Blackboard, key: &str, default: i32) -> Result<i32, String> {
    let Some(v) = number(board, key) else {
        return Ok(default);
    };
    Ok(crate::g3f::pc_blackboard_int(v as f32))
}
fn set(board: &Blackboard, key: &str) -> BTreeSet<String> {
    // GlobalDefaults.DEFAULT_SEPARATOR is '|', proved by PC.cctor 6942900.
    text(board, key)
        .unwrap_or("")
        .split('|')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// BattleUtil.TryParseGridPosition b42f90 uses unanchored GRIDPOS_REGEX
/// '\\((\\d+),(\\d+)\\)' (GlobalConsts.cctor 6942580). Invalid items skip.
pub fn parse_grid_position(input: &str) -> Result<Option<Cell>, String> {
    for (begin, ch) in input.char_indices() {
        if ch != '(' {
            continue;
        }
        let tail = &input[begin + 1..];
        let Some(end) = tail.find(')') else {
            continue;
        };
        let Some((r, c)) = tail[..end].split_once(',') else {
            continue;
        };
        if r.is_empty()
            || c.is_empty()
            || !r.bytes().all(|b| b.is_ascii_digit())
            || !c.bytes().all(|b| b.is_ascii_digit())
        {
            continue;
        }
        let row = r
            .parse()
            .map_err(|_| "Act27 grid row Int32.Parse overflow")?;
        let col = c
            .parse()
            .map_err(|_| "Act27 grid col Int32.Parse overflow")?;
        return Ok(Some(Cell { row, col }));
    }
    Ok(None)
}

#[derive(Clone, Debug)]
pub struct Act27State {
    pub config: Act27Config,
    pub board: Blackboard,
    pub mode: Mode,
    pub tiles: BTreeMap<usize, FactionTile>,
    pub tile_data: BTreeMap<usize, PaintTile>,
    pub registry: TileEntities,
    pub paint_affected: BTreeMap<Uid, bool>,
    pub additional_blacklist: BTreeSet<(i32, i32)>,
    pub retain_under_char: bool,
    pub reset_retain_ids: BTreeSet<String>,
    pub cross_on_born: bool,
    pub cross_exclude_ids: BTreeSet<String>,
    pub exclude_highland: bool,
    pub profession_mask: u32,
    pub stmbot_card: Option<usize>,
    pub suppress_city_events: bool,
    tile_order: Vec<usize>,
    // CLR Dictionary enumeration follows entry slots and reuses removed slots.
    entity_slots: Vec<Option<Uid>>,
    free_slots: Vec<usize>,
    removed_entities: Vec<Uid>,
}

impl Act27State {
    pub fn new(
        config: Act27Config,
        board: Blackboard,
        mode: Mode,
        tiles: Vec<PaintTile>,
    ) -> Result<Self, String> {
        let duration = int(&board, "duration", 60)?;
        let city = mode.is_city();
        let mut state = Self {
            retain_under_char: city && boolean(&board, "retain_tile_side_under_char"),
            reset_retain_ids: if city {
                set(&board, "paint_reset_retain_char_ids")
            } else {
                BTreeSet::new()
            },
            cross_on_born: city && boolean(&board, "paint_cross_on_unit_born"),
            cross_exclude_ids: if city
                && text(&board, "paint_cross_exclude_char_ids").is_some_and(|s| !s.is_empty())
            {
                set(&board, "paint_cross_exclude_char_ids")
            } else if city {
                config.paint_cross_exclude.clone()
            } else {
                BTreeSet::new()
            },
            exclude_highland: city && boolean(&board, "exclude_highland_paint_tiles"),
            profession_mask: if city {
                int(
                    &board,
                    "paint_profession_mask",
                    config.paint_profession_mask as i32,
                )? as u32
            } else {
                0x3ff
            },
            config,
            board,
            mode,
            tiles: BTreeMap::new(),
            tile_data: BTreeMap::new(),
            registry: TileEntities::default(),
            paint_affected: BTreeMap::new(),
            additional_blacklist: BTreeSet::new(),
            stmbot_card: None,
            suppress_city_events: false,
            tile_order: vec![],
            entity_slots: vec![],
            free_slots: vec![],
            removed_entities: vec![],
        };
        let mut sorted = tiles;
        sorted.sort_by_key(|t| (t.cell.row, t.cell.col));
        for tile in sorted {
            let index = tile.index;
            if state.tile_data.insert(index, tile).is_some() {
                return Err("Act27 duplicate tile identity".into());
            }
            if !state.blacklisted(index) {
                state.tiles.insert(
                    index,
                    FactionTile::new(state.config.tick_periodic, duration),
                );
                state.tile_order.push(index);
            }
        }
        Ok(state)
    }
    pub fn blacklisted(&self, index: usize) -> bool {
        let Some(tile) = self.tile_data.get(&index) else {
            return true;
        };
        self.config.tile_blacklist.contains(&tile.key)
            || self
                .additional_blacklist
                .contains(&(tile.cell.row, tile.cell.col))
            || (tile.height_type == 1
                && (tile.buildable_type == 0 || (self.mode.is_draw() && self.exclude_highland)))
    }
    pub fn switchable(&self, index: usize) -> bool {
        self.tiles.contains_key(&index) && !self.blacklisted(index)
    }
    /// 79bdb0: add blacklist does not reset side or remove Buffs.
    pub fn add_tile_blacklist(&mut self, index: usize) -> Result<(), String> {
        let tile = self
            .tile_data
            .get(&index)
            .ok_or("Act27 blacklist tile absent")?;
        self.additional_blacklist
            .insert((tile.cell.row, tile.cell.col));
        Ok(())
    }
    /// 79e940 deliberately does not recheck the dynamic blacklist.
    pub fn try_get_tile_side(&self, index: usize) -> Option<TileSide> {
        self.tiles.get(&index).map(|t| t.side)
    }
    pub fn check_entity_root_side<H: Act27Host>(
        &self,
        host: &H,
        uid: Uid,
        side: TileSide,
    ) -> Result<bool, String> {
        Ok(self.valid(uid)
            && host.entity(uid)?.and_then(|e| e.root).is_some_and(|tile| {
                !self.blacklisted(tile) && self.try_get_tile_side(tile) == Some(side)
            }))
    }
    fn valid(&self, uid: Uid) -> bool {
        self.registry
            .entities
            .get(&uid)
            .is_some_and(|e| !e.finished)
    }
    fn affected(&self, e: &PaintEntity) -> bool {
        e.class == EntityClass::Character
            && e.root.is_some()
            && (self.profession_mask & e.profession) == e.profession
    }
    fn ordered_entities(&self) -> Vec<Uid> {
        self.entity_slots.iter().flatten().copied().collect()
    }
    fn retained<H: Act27Host>(&self, host: &H, tile: usize) -> Result<bool, String> {
        for uid in self.ordered_entities() {
            if self.valid(uid)
                && self.paint_affected.get(&uid) == Some(&true)
                && host.entity(uid)?.is_some_and(|e| {
                    e.root == Some(tile)
                        && e.char_id
                            .as_ref()
                            .is_some_and(|id| self.reset_retain_ids.contains(id))
                })
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
    fn policy<H: Act27Host>(
        &self,
        host: &H,
        tile: usize,
        next: TileSide,
        ignore: bool,
    ) -> Result<PaintPolicy, String> {
        Ok(PaintPolicy {
            game_city_draw: self.mode.is_draw(),
            retained: !ignore
                && self.mode.is_city()
                && self.retain_under_char
                && next != TileSide::Ally
                && self.retained(host, tile)?,
        })
    }
    fn refresh<H: Act27Host>(
        &mut self,
        host: &mut H,
        uid: Uid,
        tile: usize,
        side: TileSide,
        toggle: bool,
    ) -> Result<(), String> {
        if !self.valid(uid) {
            return Ok(());
        }
        let affected = self.paint_affected.get(&uid).copied().unwrap_or(false);
        host.refresh_buffs(self, uid, tile, side, toggle, affected)
    }
    /// OnGameStart79cc60: last matching ally-deck card; then ALLY, then ENEMY.
    pub fn on_game_start<H: Act27Host>(
        &mut self,
        host: &mut H,
        ally_card_keys: &[String],
    ) -> Result<(), String> {
        self.stmbot_card = ally_card_keys.iter().rposition(|k| k == "trap_123_stmbot");
        for (key, side) in [
            ("init_ally_tiles", TileSide::Ally),
            ("init_enemy_tiles", TileSide::Enemy),
        ] {
            if let Some(value) = text(&self.board, key).map(str::to_owned) {
                for item in value.split('|') {
                    let Some(cell) = parse_grid_position(item)? else {
                        continue;
                    };
                    if let Some(tile) = self
                        .tile_data
                        .values()
                        .find(|t| t.cell.row == cell.row && t.cell.col == cell.col)
                        .map(|t| t.index)
                    {
                        if self.switchable(tile) {
                            self.toggle(host, tile, side)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }
    pub fn on_unit_born<H: Act27Host>(&mut self, host: &mut H, uid: Uid) -> Result<(), String> {
        let Some(e) = host.entity(uid)? else {
            return Ok(());
        };
        if self.valid(uid) {
            return Ok(());
        }
        let draw = self.mode.is_draw();
        let affected = draw && self.affected(&e);
        if (draw && e.class == EntityClass::Character && !affected)
            || (!draw && e.class == EntityClass::RallyPoint && e.category == 2)
        {
            return Ok(());
        }
        if self.registry.entities.contains_key(&uid) {
            return Err("Act27 birth before deferred removal of same ObjectPtr".into());
        }
        self.registry.born(uid, e.root, e.side);
        self.paint_affected.insert(uid, affected);
        if let Some(slot) = self.free_slots.pop() {
            self.entity_slots[slot] = Some(uid);
        } else {
            self.entity_slots.push(Some(uid));
        }
        if let Some(tile) = e.root.filter(|t| self.tiles.contains_key(t)) {
            if !draw && e.class == EntityClass::Character && host.tile_character(tile) != Some(uid)
            {
                return Ok(());
            }
            let side = self.tiles[&tile].side;
            self.refresh(host, uid, tile, side, false)?;
        }
        if affected {
            let cross = self.cross_on_born
                && !e
                    .char_id
                    .as_ref()
                    .is_some_and(|id| self.cross_exclude_ids.contains(id));
            if let Some(tile) = e.root {
                if cross || self.retain_under_char {
                    self.do_toggle(host, tile, TileSide::Ally, false)?;
                }
                if cross {
                    self.paint_four_neighbours(host, tile, TileSide::Ally)?;
                }
            }
        }
        Ok(())
    }
    pub fn on_unit_finish<H: Act27Host>(&mut self, host: &mut H, uid: Uid) -> Result<(), String> {
        if self.valid(uid) {
            host.leave_buffs(self, uid)?;
            self.registry.finish(uid);
            self.removed_entities.push(uid);
        }
        Ok(())
    }
    pub fn on_unit_switch_side<H: Act27Host>(
        &mut self,
        host: &mut H,
        uid: Uid,
    ) -> Result<(), String> {
        if !self.valid(uid) {
            return Ok(());
        }
        let Some(e) = host.entity(uid)? else {
            return Ok(());
        };
        if self.mode.is_draw() {
            let affected = self.affected(&e);
            self.paint_affected.insert(uid, affected);
        } else if e.class == EntityClass::Character
            && e.root
                .is_some_and(|tile| host.tile_character(tile) != Some(uid))
        {
            return Ok(());
        }
        self.registry.switch_side(uid, e.side);
        self.registry.root_changed(uid, e.root);
        if let Some(tile) = e.root.filter(|t| self.tiles.contains_key(t)) {
            self.registry.entities.get_mut(&uid).unwrap().applied_side = TileSide::None;
            // Force invalidation of the shared Buff-host cache is required on
            // this event even if an entity switched back within one callback.
            host.leave_buffs(self, uid)?;
            self.refresh(host, uid, tile, self.tiles[&tile].side, false)?;
        }
        Ok(())
    }
    /// Entity OnTrigger refreshes Buffs even on a dynamically blacklisted tile.
    pub fn on_trigger_entity<H: Act27Host>(
        &mut self,
        host: &mut H,
        uid: Uid,
    ) -> Result<(), String> {
        if !self.valid(uid) {
            return Ok(());
        }
        if let Some(e) = host.entity(uid)? {
            self.registry.root_changed(uid, e.root);
            if let Some(tile) = e.root.filter(|t| self.tiles.contains_key(t)) {
                self.refresh(host, uid, tile, self.tiles[&tile].side, false)?;
            }
        }
        Ok(())
    }
    /// EnvManager base callback is separately owned by GlobalEnvSystem.
    pub fn on_trigger_event<H: Act27Host>(
        &mut self,
        host: &mut H,
        name: &str,
    ) -> Result<bool, String> {
        if self.mode.is_draw() {
            if name == "gamecity_v2_paint_reset" {
                self.reset_paint_loop(host)?;
                return Ok(true);
            }
            if name == "FinishGame" {
                // _FlushGameCityV2DrawBattleLog79f2d0 only writes BattleLogger
                // counters; it has no gameplay consumer and is not modeled.
                return Ok(true);
            }
        }
        Ok(false)
    }
    pub fn toggle<H: Act27Host>(
        &mut self,
        host: &mut H,
        tile: usize,
        next: TileSide,
    ) -> Result<(), String> {
        if !self.switchable(tile) {
            return Ok(());
        }
        let policy = self.policy(host, tile, next, false)?;
        if policy.retained
            || (policy.game_city_draw
                && next == TileSide::Enemy
                && self.tiles[&tile].side == TileSide::Ally
                && self.tiles[&tile].ally_protected)
        {
            return Ok(());
        }
        if self.tiles[&tile].side == TileSide::None {
            self.do_toggle(host, tile, next, false)?;
        } else {
            self.tiles.get_mut(&tile).unwrap().pending_side = next;
        }
        self.tiles.get_mut(&tile).unwrap().reset_duration();
        Ok(())
    }
    pub fn do_toggle<H: Act27Host>(
        &mut self,
        host: &mut H,
        tile: usize,
        next: TileSide,
        ignore_retained: bool,
    ) -> Result<(), String> {
        if !self.switchable(tile) {
            return Ok(());
        }
        let policy = self.policy(host, tile, next, ignore_retained)?;
        if policy.retained
            || (policy.game_city_draw
                && next == TileSide::Enemy
                && self.tiles[&tile].side == TileSide::Ally
                && self.tiles[&tile].ally_protected)
        {
            let current = self.tiles[&tile].side;
            self.tiles.get_mut(&tile).unwrap().pending_side = current;
            return Ok(());
        }
        for uid in host.tile_enemies(tile) {
            self.refresh(host, uid, tile, next, true)?;
        }
        if self.mode.is_draw() {
            for uid in self.ordered_entities() {
                if self.valid(uid)
                    && self.paint_affected.get(&uid) == Some(&true)
                    && host.entity(uid)?.is_some_and(|e| e.root == Some(tile))
                {
                    self.refresh(host, uid, tile, next, true)?;
                }
            }
        } else if let Some(uid) = host.tile_character(tile) {
            self.refresh(host, uid, tile, next, true)?;
        }
        let previous = self.tiles[&tile].side;
        let ally_previous = if self.mode.is_draw() {
            self.count_ally()
        } else {
            0
        };
        if self.tile_data[&tile].key == "tile_act27side" {
            if let Mode::Act27 {
                total_target_tiles,
                finished_tiles,
            } = &mut self.mode
            {
                if previous != next {
                    if next == TileSide::Ally {
                        *finished_tiles = finished_tiles.wrapping_add(1);
                        if *finished_tiles == *total_target_tiles {
                            host.act27_finish_game(self)?;
                        }
                    }
                    if previous == TileSide::Ally {
                        if let Mode::Act27 { finished_tiles, .. } = &mut self.mode {
                            if *finished_tiles > 0 {
                                *finished_tiles -= 1;
                            }
                        }
                    }
                }
            }
        }
        let tile_state = self.tiles.get_mut(&tile).unwrap();
        tile_state.side = next;
        tile_state.pending_side = next;
        if self.mode.is_draw() {
            if next == TileSide::Ally {
                tile_state.start_ally_protect(
                    number(&self.board, "ally_protect_duration").unwrap_or(0.) as f32,
                );
            } else {
                tile_state.clear_ally_protect();
            }
        }
        if next == TileSide::Ally {
            if let Some(card) = self.stmbot_card {
                host.stmbot_card_buff(self, card)?;
            }
        }
        if self.mode.is_draw() {
            self.emit_city(host, tile, next, previous, ally_previous)?;
        }
        Ok(())
    }
    fn flush_finished(&mut self) {
        let finished = std::mem::take(&mut self.removed_entities);
        for uid in finished {
            self.paint_affected.remove(&uid);
            if let Some(slot) = self.entity_slots.iter().position(|v| *v == Some(uid)) {
                self.entity_slots[slot] = None;
                self.free_slots.push(slot);
            }
        }
        self.registry.flush_finished();
    }
    pub fn on_tick<H: Act27Host>(&mut self, host: &mut H) -> Result<(), String> {
        self.flush_finished();
        for tile in self.tile_order.clone() {
            if self.tiles.get_mut(&tile).unwrap().tick_due() {
                let state = &self.tiles[&tile];
                if state.pending_side != state.side {
                    let next = state.pending_side;
                    self.do_toggle(host, tile, next, false)?;
                    self.tiles.get_mut(&tile).unwrap().reset_duration();
                }
                self.tiles.get_mut(&tile).unwrap().reset_refresh();
            }
        }
        self.flush_finished();
        Ok(())
    }
    pub fn paint_four_neighbours<H: Act27Host>(
        &mut self,
        host: &mut H,
        tile: usize,
        side: TileSide,
    ) -> Result<(), String> {
        let cell = self
            .tile_data
            .get(&tile)
            .ok_or("Act27 neighbour root tile absent")?
            .cell;
        // GridPosition.cctor214ce40 writes NEIGHBOUR_FOUR from offsets
        // +18,+10,+20,+08, with values (1,0),(0,1),(-1,0),(0,-1).
        for (dr, dc) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            if let Some(index) = self
                .tile_data
                .values()
                .find(|t| t.cell.row == cell.row + dr && t.cell.col == cell.col + dc)
                .map(|t| t.index)
            {
                self.do_toggle(host, index, side, false)?;
            }
        }
        Ok(())
    }
    pub fn count_ally(&self) -> i32 {
        self.tiles
            .iter()
            .filter(|(&i, t)| self.switchable(i) && t.side == TileSide::Ally)
            .count() as i32
    }
    pub fn count_switchable(&self) -> i32 {
        self.tiles.keys().filter(|&&i| self.switchable(i)).count() as i32
    }
    fn emit_city<H: Act27Host>(
        &mut self,
        host: &mut H,
        tile: usize,
        next: TileSide,
        prev: TileSide,
        ally_prev: i32,
    ) -> Result<(), String> {
        // _RecordGameCityV2DrawPaint7a0cb0 maintains BattleLogger-only counts.
        if self.suppress_city_events {
            return Ok(());
        }
        if next == TileSide::Ally && prev != TileSide::Ally {
            let cell = self.tile_data[&tile].cell;
            host.city_event(
                self,
                CityEvent {
                    name: "gamecity_v2_tile_painted_to_ally",
                    board: vec![
                        ("row".into(), cell.row as f64, None),
                        ("col".into(), cell.col as f64, None),
                        ("prev_side".into(), prev as i32 as f64, None),
                    ],
                },
            )?;
        }
        // Recount after synchronous event callback, as the event can repaint.
        let total = self.count_switchable();
        if total > 0 && self.count_ally() >= total && ally_prev < total {
            host.city_event(
                self,
                CityEvent {
                    name: "gamecity_v2_paintable_board_filled",
                    board: vec![],
                },
            )?;
        }
        Ok(())
    }
    pub fn reset_paint_loop<H: Act27Host>(&mut self, host: &mut H) -> Result<(), String> {
        self.suppress_city_events = true;
        let result = (|| {
            for tile in self.tile_order.clone() {
                let side = self.tiles[&tile].side;
                if side != TileSide::None
                    && !(side == TileSide::Ally && self.retained(host, tile)?)
                {
                    self.do_toggle(host, tile, TileSide::None, true)?;
                }
            }
            Ok(())
        })();
        self.suppress_city_events = false;
        result
    }
    /// CalculateScore79be60: every ALLY dictionary tile, even now blacklisted.
    /// The increasing amount is applied once per tile, not just returned.
    pub fn calculate_score<H: Act27Host>(
        &mut self,
        host: &mut H,
        mut basic: i32,
        add: i32,
    ) -> Result<i32, String> {
        if !self.mode.is_city() {
            return Ok(0);
        }
        let mut total = 0i32;
        for tile in self.tile_order.clone() {
            if self.tiles[&tile].side == TileSide::Ally {
                host.city_tile_score(self, basic)?;
                total = total.wrapping_add(basic);
                basic = basic.wrapping_add(add);
            }
        }
        Ok(total)
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "act27_environment_tests.rs"]
mod tests;
