//! PC rule-spec Act46SideBattleManager gameplay.
//!
//! Source bodies: 7c8990 AddAreaSp; 7c8cd0 AvalancheForCharacterFromOutside;
//! 7c8f10 BanAreaSkill; 7c99a0 GetAvalancheAreaIndex; 7c9aa0 Init;
//! 7c9d40/7c9fd0 OnAreaExpand/Reset; 7ca250 OnBlockChanged;
//! 7ca470 OnEnemyInteractWithAvalancheArea; 7cace0 TriggerAvalanche;
//! 7cb4e0 TryGetRebuiltNpcRoute; 7cb950 _CheckBuildable;
//! 7cd150 _DealRebuildList; 7cdc60 _InitMapIfNot; 7cdff0 _IsAvalancheArea;
//! 7ce1b0/7ce4a0 _OnAvalancheCharacter/Enemy; 7ce720 _OnAvalancheTrapBorn;
//! 7cecd0/7cef60/7cf090/7cf1d0 born/finish; 7d08a0 _SearchAddition;
//! 7d0f20 _UpdateProtectedGrids; 7e4ad0 avalanche comparison.
//!
//! Rendering, resources, pools, audio, animator and camera objects are outside
//! this module. tile_on/tile_off only reach the snow-effect executor; that
//! producer and its action wrapper are omitted, with no substitute state/Host.
//! Host calls are mandatory fallible gameplay operations, never marker success.
use crate::{data::Cell, fp::Fp, world::Uid};
use serde_json::Value;
use std::collections::BTreeMap;

pub type Result<T> = std::result::Result<T, String>;
/// get_eventGroups 7d1920: UnitBorn, UnitFinish, GameStart,
/// WaveWillStart, GameOver (native BattleEvent values, in registration order).
pub const BATTLE_EVENT_GROUPS: [i32; 5] = [5, 6, 2, 44, 3];
type Grid = (i32, i32);
fn grid(c: Cell) -> Grid {
    (c.row, c.col)
}
fn cell(g: Grid) -> Cell {
    Cell { row: g.0, col: g.1 }
}
fn plus(a: Cell, b: Cell) -> Cell {
    Cell {
        row: a.row.wrapping_add(b.row),
        col: a.col.wrapping_add(b.col),
    }
}

/// Native HashSet enumeration scans occupied slots; Remove reuses slots LIFO.
/// In particular this is not a sort by entity UID or by deployment time.
#[derive(Clone, Debug)]
pub struct Slots<T> {
    slots: Vec<Option<T>>,
    free: Vec<usize>,
}
impl<T> Default for Slots<T> {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
        }
    }
}
impl<T: Eq + Clone> Slots<T> {
    pub fn values(&self) -> Vec<T> {
        self.slots.iter().flatten().cloned().collect()
    }
    pub fn insert(&mut self, value: T) -> bool {
        if self.slots.iter().flatten().any(|v| *v == value) {
            return false;
        }
        if let Some(i) = self.free.pop() {
            self.slots[i] = Some(value);
        } else {
            self.slots.push(Some(value));
        }
        true
    }
    pub fn remove(&mut self, value: &T) -> bool {
        let Some(i) = self.slots.iter().position(|v| v.as_ref() == Some(value)) else {
            return false;
        };
        self.slots[i] = None;
        self.free.push(i);
        // Native Remove resets lastIndex/freeList when Count becomes zero.
        if self.slots.iter().all(Option::is_none) {
            self.clear();
        }
        true
    }
    pub fn clear(&mut self) {
        self.slots.clear();
        self.free.clear();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitKind {
    Character,
    Trap,
    Enemy,
    Other,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skill {
    Absent,
    Running,
    Recovering,
}

/// Actual getters/inheritance facts, not projected category/Side guesses.
#[derive(Clone, Debug)]
pub struct Unit {
    pub id: String,
    pub kind: UnitKind,
    pub valid: bool,
    pub alive: bool,
    /// VisualObject.gridPosition; distinct from Enemy.cached rootTile.
    pub grid_position: Cell,
    pub root_tile: Option<Cell>,
    pub direction: i32,
    /// ProfessionCategory is already a mask; CheckProfessionMask is subset.
    pub profession: u32,
    pub mode: i32,
    pub last_finish_reason: i32,
    /// Token.get_category (virtual slot 0x31), used only for Trap branch.
    /// Same-version metadata resolves slot49; Trap inherits Token override.
    pub trap_category: i32,
    pub hp_ratio: Fp,
    pub sp_ratio: Fp,
    pub skill: Skill,
    pub motion: i32,
    /// Native MASS_LEVEL Attributes.GetValue(0x17), before FP->int conversion.
    pub mass_level: Fp,
}

#[derive(Clone, Debug)]
pub struct Tile {
    pub buildable_type: i32,
    /// Tile.GetCharacter and slotEnumerator are distinct native queries.
    pub character: Option<Uid>,
    pub characters: Vec<Uid>,
    pub enemies: Vec<Uid>,
}

#[derive(Clone, Copy, Debug)]
pub struct Rebuild {
    pub destination: Cell,
    pub hp_ratio: Fp,
    pub sp_ratio: Fp,
}

/// The production adapter must execute these actual operations. An unavailable
/// specific Host is an Err at that call, not a refusal of unrelated methods.
pub trait Host {
    /// None is an actually destroyed ObjectPtr. Missing getter evidence is Err.
    fn unit(&mut self, uid: Uid) -> Result<Option<Unit>>;
    fn tile(&mut self, position: Cell) -> Result<Option<Tile>>;
    /// Dispatch GlobalEnvSystem.OnEnvChanged through every registered executor,
    /// retaining the environment blackboard and null sourceNullable.
    fn env_changed(&mut self, target: Uid, status: &str) -> Result<()>;
    /// Modifier.NewSp(amount, target, target), Entity.ApplyModifier(false).
    fn apply_sp(&mut self, target: Uid, amount: Fp) -> Result<bool>;
    /// Native CalculatePushForce(forceLevel, current massLevel), MathUtil.LE,
    /// Enemy.OnPush(direction vector, force, true). No substitute distance.
    fn avalanche_push(&mut self, enemy: Uid, direction: i32, force_level: i32) -> Result<()>;
    /// _DealRebuildList: FindCard(cardUid); if absent return Ok(None). Otherwise
    /// SetExternWithdrawGainCostFlag(false), CreateCardBuffByCardWithBlackboard
    /// with this environment board and sourceCard, MoveLikeRespawnExternal(
    /// tile, original direction, false, 0, true, true). Restore NEW entity HP/SP
    /// using NewHp((savedRatio-currentRatio)*newMaxHp), NewSp analogous, both
    /// SetSharedFlag(7); NewHp's flag byte is cleared. Return the new UID only
    /// on native success. The manager emits success on the ORIGINAL entity.
    fn rebuild_character(
        &mut self,
        original: Uid,
        saved: Rebuild,
        blackboard: &BTreeMap<String, f32>,
    ) -> Result<Option<Uid>>;
    /// Map.GenerateRuntimeExtraRoute: start=end=position, empty checkpoints,
    /// visitEveryCheckPoint=false; Enemy.TryReassignRouteAndCacheOrigin.
    fn reassign_npc_route(&mut self, npc: Uid, position: Cell) -> Result<bool>;
}

#[derive(Clone, Copy, Debug)]
pub struct AvalancheGrid {
    pub index: i32,
    /// Native CLR zero index/blocker, Init writes state=-1. 0=expandable,
    /// 1=expanded, 2=base. Positive is active, not a boolean producer.
    pub state: i32,
    pub blocker: bool,
}
impl Default for AvalancheGrid {
    fn default() -> Self {
        Self {
            index: 0,
            state: -1,
            blocker: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Area {
    pub index: i32,
    pub direction: i32,
    pub trap: Uid,
    pub characters: Slots<Uid>,
    pub enemies: Slots<Uid>,
    pub next_expanding_direction: usize,
    pub grids: Slots<Grid>,
    pub additional_grids: Slots<Grid>,
    pub protected: BTreeMap<Grid, i32>,
    pub blockers: Slots<Uid>,
}
impl Area {
    fn new(index: i32, direction: i32, trap: Uid) -> Self {
        Self {
            index,
            direction,
            trap,
            characters: Slots::default(),
            enemies: Slots::default(),
            next_expanding_direction: 0,
            grids: Slots::default(),
            additional_grids: Slots::default(),
            protected: BTreeMap::new(),
            blockers: Slots::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub avalanche_traps: Vec<String>,
    pub artificial_highland: Vec<String>,
    pub special_highland: BTreeMap<String, Vec<i32>>,
    pub enemy_born: String,
    pub character_born: String,
    pub enemy_avalanche: String,
    pub character_fail: String,
    pub character_success: String,
    pub trap_banned: String,
    pub trap_unbanned: String,
    pub blocker_avalanche: String,
    pub wave_start: String,
    pub npc_id: String,
    pub npc_born: String,
    pub char_sp_key: String,
    pub force_level: i32,
}
fn text(v: &Value, key: &str) -> Result<String> {
    v[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("Act46 {key}: authored string missing"))
}
fn integer(v: &Value, key: &str) -> Result<i32> {
    v[key]
        .as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| format!("Act46 {key}: authored int missing"))
}
fn boolean(v: &Value, key: &str) -> Result<bool> {
    match v[key].as_bool() {
        Some(b) => Ok(b),
        None => match v[key].as_i64() {
            Some(0) => Ok(false),
            Some(1) => Ok(true),
            _ => Err(format!("Act46 {key}: authored bool missing")),
        },
    }
}
fn strings(v: &Value, key: &str) -> Result<Vec<String>> {
    v[key]
        .as_array()
        .ok_or_else(|| format!("Act46 {key}: authored list missing"))?
        .iter()
        .map(|s| {
            s.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("Act46 {key}: non-string"))
        })
        .collect()
}
impl Config {
    pub fn from_fields(v: &Value) -> Result<Self> {
        if !boolean(v, "m_Enabled")? {
            return Err("Act46 disabled manager lifecycle".into());
        }
        let mut special_highland = BTreeMap::new();
        for t in v["_specialModeArtificialHighLandTrapIds"]
            .as_array()
            .ok_or("Act46 special highland definitions absent")?
        {
            let modes = t["unbuildableModes"]
                .as_array()
                .ok_or("Act46 unbuildableModes absent")?
                .iter()
                .map(|m| {
                    m.as_i64()
                        .and_then(|v| i32::try_from(v).ok())
                        .ok_or_else(|| "Act46 mode is not int".to_owned())
                })
                .collect::<Result<Vec<_>>>()?;
            let id = text(t, "trapId")?;
            // Native list permits repeated ids; each matching entry can veto.
            special_highland
                .entry(id)
                .or_insert_with(Vec::new)
                .extend(modes);
        }
        Ok(Self {
            avalanche_traps: strings(v, "_avalancheTrapKeys")?,
            artificial_highland: strings(v, "_artificialHighLandTrapIds")?,
            special_highland,
            enemy_born: text(v, "_enemyBornStatus")?,
            character_born: text(v, "_characterBornStatus")?,
            enemy_avalanche: text(v, "_enemyAvalancheStatus")?,
            character_fail: text(v, "_characterAvalancheFailStatus")?,
            character_success: text(v, "_characterAvalancheSuccessStatus")?,
            trap_banned: text(v, "_trapBannedStatus")?,
            trap_unbanned: text(v, "_trapUnbannedStatus")?,
            blocker_avalanche: text(v, "_blockerAvalancheStartStatus")?,
            wave_start: text(v, "_waveWillStartStatus")?,
            npc_id: text(v, "_npcId")?,
            npc_born: text(v, "_npcBornStatus")?,
            char_sp_key: text(v, "_charSpKey")?,
            force_level: integer(v, "_forceLevel")?,
        })
    }
}

#[derive(Clone, Debug)]
pub struct State {
    pub config: Config,
    pub width: i32,
    pub height: i32,
    pub map: Vec<AvalancheGrid>,
    pub map_initialized: bool,
    pub game_started: bool,
    pub areas: BTreeMap<i32, Area>,
    pub check_points: BTreeMap<i32, Cell>,
    pub check_point_index: i32,
    pub npc: Option<Uid>,
    pub char_sp: i32,
    /// Original Blackboard Single values; TryGetInt must precede FP quantization.
    pub blackboard: BTreeMap<String, f32>,
    /// Native GridPosition.DIRECTIONS in SharedConsts.Direction order.
    pub directions: Vec<Cell>,
    /// Dictionary enumeration is insertion order on this append-only batch.
    pub wait_to_rebuild: Vec<(Uid, Rebuild)>,
    pub checked: Vec<Uid>,
}

impl State {
    /// Only constructors with Act46SideBattleManager are admitted. Executor
    /// creation/validation belongs to the shared EnvActionToUnit loader.
    pub fn from_asset(
        key: &str,
        width: i32,
        height: i32,
        blackboard: BTreeMap<String, f32>,
        directions: Vec<Cell>,
    ) -> Result<Option<Self>> {
        static ASSETS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
        let assets = ASSETS.get_or_init(|| {
            serde_json::from_str(crate::rule_data_str!("env_system_assets.json"))
                .expect("env assets")
        });
        let Some(cs) = assets["entities"][key.to_ascii_lowercase()]["components"].as_array() else {
            return Ok(None);
        };
        let mut managers = cs.iter().filter(|c| c["class"] == "Act46SideBattleManager");
        let Some(manager) = managers.next() else {
            return Ok(None);
        };
        if managers.next().is_some() {
            return Err("Act46 multiple managers".into());
        }
        Self::new(
            Config::from_fields(&manager["fields"])?,
            width,
            height,
            blackboard,
            directions,
        )
        .map(Some)
    }
    pub fn new(
        config: Config,
        width: i32,
        height: i32,
        blackboard: BTreeMap<String, f32>,
        directions: Vec<Cell>,
    ) -> Result<Self> {
        if width < 0 || height < 0 {
            return Err("Act46 negative map size".into());
        }
        if directions.is_empty() || directions.iter().any(|d| d.row.abs() + d.col.abs() != 1) {
            return Err("Act46 native GridPosition.DIRECTIONS missing/invalid".into());
        }
        let count = usize::try_from(i64::from(width) * i64::from(height))
            .map_err(|_| "Act46 map extent overflow")?;
        // Blackboard.GetIntOrDefault(_charSpKey,1,false), a native default.
        let char_sp = blackboard
            .get(&config.char_sp_key)
            .map(|v| crate::g3f::pc_blackboard_int(*v))
            .unwrap_or(1);
        Ok(Self {
            config,
            width,
            height,
            map: vec![AvalancheGrid::default(); count],
            map_initialized: false,
            game_started: false,
            areas: BTreeMap::new(),
            check_points: BTreeMap::new(),
            check_point_index: 0,
            npc: None,
            char_sp,
            blackboard,
            directions,
            wait_to_rebuild: Vec::new(),
            checked: Vec::new(),
        })
    }
    pub fn valid_grid(&self, p: Cell) -> bool {
        p.row >= 0 && p.col >= 0 && p.row < self.height && p.col < self.width
    }
    fn offset(&self, p: Cell) -> Option<usize> {
        self.valid_grid(p)
            .then(|| (p.row * self.width + p.col) as usize)
    }
    pub fn grid_data(&self, p: Cell) -> Option<&AvalancheGrid> {
        self.offset(p).map(|i| &self.map[i])
    }
    fn direction(&self, d: i32) -> Result<Cell> {
        self.directions
            .get(usize::try_from(d).map_err(|_| "Act46 negative direction")?)
            .copied()
            .ok_or_else(|| "Act46 direction index out of range".into())
    }
    pub fn is_avalanche_area(&self, p: Cell) -> bool {
        self.grid_data(p).is_some_and(|g| g.state > 0)
    }
    pub fn area_index(&self, p: Cell) -> i32 {
        self.grid_data(p)
            .filter(|g| g.state > 0)
            .map_or(-1, |g| g.index)
    }
    pub fn area_direction(&self, p: Cell) -> i32 {
        self.areas
            .get(&self.area_index(p))
            .map_or(-1, |a| a.direction)
    }

    /// _InitMapIfNot 7cdc60; exact same-version literal keys resolved from
    /// DAT_188c5af98 / DAT_188bb5f10 / DAT_188bb6160 in PC DLL+metadata.
    pub fn init_map(
        &mut self,
        tiles: impl IntoIterator<Item = (Cell, BTreeMap<String, f32>)>,
    ) -> Result<()> {
        if self.map_initialized {
            return Ok(());
        }
        self.map_initialized = true;
        for (p, bb) in tiles {
            let i = self.offset(p).ok_or("Act46 init tile outside map")?;
            let checkpoint = bb
                .get("check_point_index")
                .map_or(-1, |v| crate::g3f::pc_blackboard_int(*v));
            if checkpoint >= 0 {
                self.check_points.insert(checkpoint, p);
            }
            let index = bb
                .get("avalanche_index")
                .map_or(-1, |v| crate::g3f::pc_blackboard_int(*v));
            if index > 0 {
                self.map[i].index = index;
                self.map[i].state = bb
                    .get("avalanche_state")
                    .map_or(0, |v| crate::g3f::pc_blackboard_int(*v));
            }
        }
        Ok(())
    }
    pub fn game_start(&mut self) {
        self.game_started = true;
        self.assign_base_grids();
    }
    /// _OnGameOver 7cf300 clears owned collections but does not rewrite map
    /// flags, checkpoint index, NPC ObjectPtr or the gameStarted field.
    pub fn game_over(&mut self) {
        self.areas.clear();
        self.wait_to_rebuild.clear();
        self.checked.clear();
        self.check_points.clear();
    }
    fn assign_base_grids(&mut self) {
        for row in 0..self.height {
            for col in 0..self.width {
                let p = Cell { row, col };
                let g = self.map[(row * self.width + col) as usize];
                if g.state == 2 {
                    if let Some(a) = self.areas.get_mut(&g.index) {
                        a.grids.insert(grid(p));
                    }
                }
            }
        }
    }
    pub fn born<H: Host>(&mut self, host: &mut H, uid: Uid) -> Result<()> {
        let Some(u) = host.unit(uid)? else {
            return Ok(());
        };
        if !u.valid || !u.alive {
            return Ok(());
        }
        match u.kind {
            UnitKind::Character | UnitKind::Trap => {
                let p = u.grid_position;
                if profession(0x100, u.profession) && self.config.avalanche_traps.contains(&u.id) {
                    let p = u.root_tile.ok_or("Act46 avalanche Trap.rootTile missing")?;
                    let i = self
                        .offset(p)
                        .ok_or("Act46 avalanche trap tile outside map")?;
                    self.direction(u.direction)?;
                    let index = self.map[i].index;
                    if self.areas.contains_key(&index) {
                        return Err(format!("Act46 duplicate avalanche area {index}"));
                    }
                    self.areas.insert(index, Area::new(index, u.direction, uid));
                    if self.game_started {
                        self.assign_base_grids();
                    }
                    return Ok(());
                }
                let index = self.area_index(p);
                if let Some(a) = self.areas.get_mut(&index) {
                    a.characters.insert(uid);
                    if profession(0x27f, u.profession) && u.last_finish_reason != 12 {
                        host.env_changed(uid, &self.config.character_born)?;
                    }
                }
            }
            UnitKind::Enemy => {
                if u.id == self.config.npc_id {
                    host.env_changed(uid, &self.config.npc_born)?;
                    self.npc = Some(uid);
                }
                host.env_changed(uid, &self.config.enemy_born)?;
            }
            UnitKind::Other => {}
        }
        Ok(())
    }
    pub fn finished<H: Host>(&mut self, host: &mut H, uid: Uid) -> Result<()> {
        let Some(u) = host.unit(uid)? else {
            return Ok(());
        };
        let p = u.grid_position;
        let index = self.area_index(p);
        if let Some(a) = self.areas.get_mut(&index) {
            match u.kind {
                UnitKind::Character | UnitKind::Trap => {
                    a.characters.remove(&uid);
                }
                UnitKind::Enemy => {
                    a.enemies.remove(&uid);
                }
                UnitKind::Other => {}
            }
        }
        Ok(())
    }
    pub fn wave_will_start<H: Host>(&mut self, host: &mut H) -> Result<()> {
        if let Some(uid) = self.npc {
            if host.unit(uid)?.is_some_and(|u| u.valid) {
                host.env_changed(uid, &self.config.wave_start)?;
            }
        }
        Ok(())
    }
    pub fn expand<H: Host>(&mut self, host: &mut H, p: Cell) -> Result<()> {
        let index = self.area_index(p);
        if index < 1 || !self.areas.contains_key(&index) {
            return Ok(());
        }
        let mut added = Slots::default();
        for _ in 0..self.directions.len() {
            let a = &self.areas[&index];
            let d = self.directions[a.next_expanding_direction];
            let sources = a
                .grids
                .values()
                .into_iter()
                .chain(a.additional_grids.values())
                .collect::<Vec<_>>();
            for source in sources {
                let p = plus(cell(source), d);
                if let Some(i) = self.offset(p) {
                    if self.map[i].index == index && self.map[i].state == 0 {
                        self.map[i].state = 1;
                        added.insert(grid(p));
                    }
                }
            }
            let a = self.areas.get_mut(&index).unwrap();
            a.next_expanding_direction = (a.next_expanding_direction + 1) % self.directions.len();
            if !added.values().is_empty() {
                break;
            }
        }
        for g in added.values() {
            self.areas
                .get_mut(&index)
                .unwrap()
                .additional_grids
                .insert(g);
            let Some(t) = host.tile(cell(g))? else {
                continue;
            };
            for uid in t.enemies {
                self.areas.get_mut(&index).unwrap().enemies.insert(uid);
            }
            for uid in t.characters {
                if host.unit(uid)?.is_some_and(|u| u.valid && u.alive) {
                    self.areas.get_mut(&index).unwrap().characters.insert(uid);
                }
            }
        }
        Ok(())
    }
    pub fn reset<H: Host>(&mut self, host: &mut H, p: Cell) -> Result<()> {
        let index = self.area_index(p);
        let Some(a) = self.areas.get(&index) else {
            return Ok(());
        };
        let added = a.additional_grids.values();
        // Native clears map state first, then removes enumerated occupants.
        for &g in &added {
            let i = self
                .offset(cell(g))
                .ok_or("Act46 reset invalid additional grid")?;
            self.map[i].state = 0;
        }
        for g in added {
            if let Some(t) = host.tile(cell(g))? {
                let a = self.areas.get_mut(&index).unwrap();
                for uid in t.enemies {
                    a.enemies.remove(&uid);
                }
                for uid in t.characters {
                    a.characters.remove(&uid);
                }
            }
        }
        let a = self.areas.get_mut(&index).unwrap();
        a.additional_grids.clear();
        a.next_expanding_direction = 0;
        Ok(())
    }
    pub fn block_changed<H: Host>(&mut self, host: &mut H, uid: Uid, activate: bool) -> Result<()> {
        let Some(u) = host.unit(uid)? else {
            return Ok(());
        };
        let p = u.grid_position;
        let index = self.area_index(p);
        if index < 1 || !self.areas.contains_key(&index) {
            return Ok(());
        }
        let a = self.areas.get_mut(&index).unwrap();
        if activate {
            a.blockers.insert(uid);
        } else {
            a.blockers.remove(&uid);
        }
        let i = self.offset(p).ok_or("Act46 blocker tile outside map")?;
        self.map[i].blocker = activate;
        self.update_protected(p)
    }
    fn update_protected(&mut self, p: Cell) -> Result<()> {
        let Some(g) = self.grid_data(p).copied() else {
            return Ok(());
        };
        if g.index < 1 {
            return Ok(());
        }
        let Some(a) = self.areas.get(&g.index) else {
            return Ok(());
        };
        let d = self.direction(a.direction)?;
        let mut at = p;
        while let Some(current) = self.grid_data(at) {
            if current.index != g.index {
                break;
            }
            let n = self
                .areas
                .get_mut(&g.index)
                .unwrap()
                .protected
                .entry(grid(at))
                .or_insert(0);
            if g.blocker {
                *n = n.wrapping_add(1);
            } else if *n > 0 {
                *n -= 1;
            }
            at = plus(at, d);
        }
        Ok(())
    }
    pub fn unprotected_area(&self, p: Cell) -> bool {
        let Some(g) = self.grid_data(p) else {
            return false;
        };
        let Some(a) = self.areas.get(&g.index) else {
            return false;
        };
        g.index > 0
            && g.state > 0
            && !g.blocker
            && a.protected.get(&grid(p)).copied().unwrap_or(0) < 1
    }
    pub fn enemy_interact<H: Host>(
        &mut self,
        host: &mut H,
        uid: Uid,
        enter: bool,
        index: i32,
    ) -> Result<()> {
        if index < 1 {
            return Ok(());
        }
        let Some(u) = host.unit(uid)? else {
            return Ok(());
        };
        if u.kind != UnitKind::Enemy || !u.valid || !u.alive || u.root_tile.is_none() {
            return Ok(());
        }
        let Some(a) = self.areas.get_mut(&index) else {
            return Ok(());
        };
        if !enter {
            a.enemies.remove(&uid);
            return Ok(());
        }
        // Charge is not conditioned on HashSet.Add's bool result.
        a.enemies.insert(uid);
        let trap = a.trap;
        let Some(t) = host.unit(trap)? else {
            return Ok(());
        };
        if u.motion == 1 || t.kind != UnitKind::Character && t.kind != UnitKind::Trap {
            return Ok(());
        }
        let sp = u.mass_level.floor_int() as i32;
        if sp < 1 || t.skill != Skill::Recovering {
            return Ok(());
        }
        host.apply_sp(trap, Fp::from_int(i64::from(sp)))?;
        Ok(())
    }
    pub fn add_sp<H: Host>(&mut self, host: &mut H, p: Cell, sp: i32) -> Result<bool> {
        let Some(a) = self.areas.get(&self.area_index(p)) else {
            return Ok(false);
        };
        let trap = a.trap;
        let Some(t) = host.unit(trap)? else {
            return Ok(false);
        };
        if !matches!(t.kind, UnitKind::Character | UnitKind::Trap) {
            return Ok(false);
        }
        if t.skill != Skill::Recovering {
            return Ok(true);
        }
        host.apply_sp(
            trap,
            Fp::from_int(i64::from(if sp < 0 { self.char_sp } else { sp })),
        )
    }
    pub fn ban_skill<H: Host>(&mut self, host: &mut H, p: Cell, ban: bool) -> Result<bool> {
        let Some(a) = self.areas.get(&self.area_index(p)) else {
            return Ok(false);
        };
        if host.unit(a.trap)?.is_none() {
            return Ok(false);
        }
        host.env_changed(
            a.trap,
            if ban {
                &self.config.trap_banned
            } else {
                &self.config.trap_unbanned
            },
        )?;
        Ok(true)
    }
    fn save_rebuild(&mut self, uid: Uid, to: Cell, u: &Unit) {
        let saved = Rebuild {
            destination: to,
            hp_ratio: u.hp_ratio,
            sp_ratio: u.sp_ratio,
        };
        if let Some((_, old)) = self.wait_to_rebuild.iter_mut().find(|(id, _)| *id == uid) {
            *old = saved;
        } else {
            self.wait_to_rebuild.push((uid, saved));
        }
    }
    pub(crate) fn check_buildable<H: Host>(
        &mut self,
        host: &mut H,
        uid: Uid,
        direction: i32,
        recursive: bool,
    ) -> Result<bool> {
        let u = host
            .unit(uid)?
            .ok_or("Act46 _CheckBuildable Character missing")?;
        if profession(0x180, u.profession) {
            return Ok(false);
        }
        let from = u.grid_position;
        let to = plus(from, self.direction(direction)?);
        if !self.valid_grid(to) {
            return Ok(false);
        }
        let Some(t) = host.tile(to)? else {
            return Ok(false);
        };
        if let Some(other) = t.character {
            let occupant = host
                .unit(other)?
                .ok_or("Act46 Tile.GetCharacter destroyed pointer")?;
            if !self.config.artificial_highland.contains(&occupant.id) {
                if !recursive {
                    return Ok(false);
                }
                if self.area_index(occupant.grid_position) != self.area_index(from) {
                    return Ok(false);
                }
                if !self.check_buildable(host, other, direction, true)? {
                    return Ok(false);
                }
            } else if self
                .config
                .special_highland
                .get(&occupant.id)
                .is_some_and(|m| m.contains(&occupant.mode))
            {
                return Ok(false);
            }
        } else if t.buildable_type == 0 {
            return Ok(false);
        }
        self.save_rebuild(uid, to, &u);
        Ok(true)
    }
    fn avalanche_character<H: Host>(&mut self, host: &mut H, uid: Uid) -> Result<()> {
        let Some(u) = host.unit(uid)? else {
            return Ok(());
        };
        if u.kind == UnitKind::Trap {
            if u.trap_category != 1 {
                return Ok(());
            }
        } else if profession(0x2ff, u.profession) {
            let p = u.grid_position;
            let index = self.area_index(p);
            let Some(a) = self.areas.get(&index) else {
                return Ok(());
            };
            let direction = a.direction;
            if self.checked.contains(&uid) {
                return Ok(());
            }
            self.checked.push(uid);
            if self.check_buildable(host, uid, direction, true)? {
                return Ok(());
            }
        }
        host.env_changed(uid, &self.config.character_fail)
    }
    pub fn deal_rebuilds<H: Host>(&mut self, host: &mut H) -> Result<()> {
        // Dictionary insertion order puts recursively freed destinations first.
        for (uid, saved) in self.wait_to_rebuild.clone() {
            if host
                .rebuild_character(uid, saved, &self.blackboard)?
                .is_some()
            {
                host.env_changed(uid, &self.config.character_success)?;
            }
        }
        self.wait_to_rebuild.clear();
        self.checked.clear();
        Ok(())
    }
    pub fn trigger<H: Host>(&mut self, host: &mut H, p: Cell) -> Result<()> {
        let index = self.area_index(p);
        let Some(a) = self.areas.get(&index) else {
            return Ok(());
        };
        let enemies = a.enemies.values();
        let characters = a.characters.values();
        let direction = a.direction;
        for uid in enemies {
            let Some(u) = host.unit(uid)? else {
                continue;
            };
            if !u.valid {
                continue;
            }
            let p = u.grid_position;
            if self.areas[&index]
                .protected
                .get(&grid(p))
                .copied()
                .unwrap_or(0)
                > 0
            {
                continue;
            }
            if u.alive {
                host.env_changed(uid, &self.config.enemy_avalanche)?;
                host.avalanche_push(uid, direction, self.config.force_level)?;
            }
        }
        self.wait_to_rebuild.clear();
        self.checked.clear();
        let d = self.direction(direction)?;
        let mut ordered = Vec::new();
        for uid in characters {
            // Native comparator dereferences Character before ObjectPtr validity
            // is tested by the iteration. Keep missing facts explicit.
            let u = host
                .unit(uid)?
                .ok_or("Act46 avalanche sort Character pointer missing")?;
            let p = u.grid_position;
            ordered.push((uid, p));
        }
        crate::systems::sched_k2::introsort(&mut ordered, &|a, b| {
            let delta = if d.row == 0 {
                b.1.col.wrapping_sub(a.1.col)
            } else {
                b.1.row.wrapping_sub(a.1.row)
            };
            if d.row + d.col < 1 {
                delta.wrapping_neg()
            } else {
                delta
            }
        });
        for (uid, _) in ordered {
            if let Some(u) = host.unit(uid)? {
                if !u.valid {
                    continue;
                }
                // PC machine code 7cb281 call TryGetValue; 7cb286 test al;
                // 7cb28a cmp [rsp+30],0; 7cb28f jg loop-next. The C output
                // drops this branch. Same protection filter as the Enemy loop.
                if self.areas[&index]
                    .protected
                    .get(&grid(u.grid_position))
                    .copied()
                    .unwrap_or(0)
                    > 0
                {
                    continue;
                }
                self.avalanche_character(host, uid)?;
            }
        }
        self.deal_rebuilds(host)?;
        for uid in self.areas[&index].blockers.values() {
            if host.unit(uid)?.is_some_and(|u| u.valid && u.alive) {
                host.env_changed(uid, &self.config.blocker_avalanche)?;
            }
        }
        Ok(())
    }
    pub fn avalanche_from_outside<H: Host>(
        &mut self,
        host: &mut H,
        uid: Uid,
        direction: i32,
    ) -> Result<bool> {
        let Some(u) = host.unit(uid)? else {
            return Ok(false);
        };
        if !u.valid || !u.alive || !matches!(u.kind, UnitKind::Character | UnitKind::Trap) {
            return Ok(false);
        }
        if u.kind == UnitKind::Trap {
            if u.trap_category != 1 {
                return Ok(false);
            }
            host.env_changed(uid, &self.config.character_fail)?;
            return Ok(true);
        }
        if !profession(0x27f, u.profession) {
            return Ok(false);
        }
        self.wait_to_rebuild.clear();
        if self.check_buildable(host, uid, direction, false)? {
            self.deal_rebuilds(host)?;
            return Ok(true);
        }
        host.env_changed(uid, &self.config.character_fail)?;
        Ok(false)
    }
    pub fn rebuild_npc_route<H: Host>(&mut self, host: &mut H, uid: Uid) -> Result<bool> {
        if self.check_point_index < 0 || self.check_point_index as usize >= self.check_points.len()
        {
            return Ok(false);
        }
        let p = *self
            .check_points
            .get(&self.check_point_index)
            .ok_or("Act46 NPC checkpoint dictionary has a missing sequential key")?;
        self.check_point_index = self.check_point_index.wrapping_add(1);
        host.reassign_npc_route(uid, p)
    }
}

/// BattleUtil.CheckProfessionMask b40670: includes the zero-category case.
fn profession(mask: u32, category: u32) -> bool {
    mask & category == category
}

/// Action classes keep their authored target-role fields for the shared action
/// snapshot resolver. `execute` receives that resolved target and source.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub target_type: String,
    pub source_type: Option<String>,
    pub kind: ActionKind,
    /// Actual inherited board operands captured by the ordinary graph binder;
    /// live named/slot writes take precedence in the production adapter.
    pub initial: BTreeMap<String, f32>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum ActionKind {
    AddSp { key: String, value: i32 },
    Expand { expand: bool },
    AssignIndex { key: String },
    Outside,
    Ban { ban: bool },
    IsArea,
    Block { activate: bool },
    EnemyInteract { key: String, enter: bool },
    RebuildNpc,
    Trigger,
}
/// Gameplay classes dispatched by Action::from_node and the shared interpreter.
pub const NODE_KINDS: &[&str] = &[
    "Act46SideAddAreaSP",
    "Act46SideAreaExpandOrReset",
    "Act46SideAssignAvalancheAreaIndexToBB",
    "Act46SideAvalancheForCharacterFromOutside",
    "Act46SideBanAreaSkill",
    "Act46SideIsInAvalancheArea",
    "Act46SideOnBlockChanged",
    "Act46SideOnEnemyInteractWithAvalancheArea",
    "Act46SideRebuildNpcRoute",
    "Act46SideTriggerAvalanche",
];
/// PC CreateAreaGridFx10804c0 -> manager7c9290 -> typed
/// OnEnvEvent<GridPosition>47045e0. Actual env_037 receivers are the empty
/// base generic4819bc0 and EnvEffectToGridPosition46f0f00, which only updates
/// effect queues consumed by UpdateGridEffect76fcd0. It does not call the
/// distinct Entity/Tile OnEnvChanged gameplay executors.
/// SwitchAreaAnimatorState1081170 -> manager7cabd0 only writes the
/// RangeLineEffectHandler animator state. Both complete presentation chains
/// are omitted without replacement state or successful gameplay actions.
/// The gameplay loader removes them; they produce no replacement state.
pub fn is_presentation_action(class: &str) -> bool {
    matches!(
        class,
        "Act46SideCreateAreaGridFx" | "Act46SideSwitchAreaAnimatorState"
    )
}
impl Action {
    /// None means another class. Animator-only action is intentionally excluded
    /// from gameplay graphs by the caller, never represented by fake success.
    pub fn from_node(v: &Value) -> Option<Result<Self>> {
        let ty = v["$type"].as_str()?.rsplit('+').next()?.split(',').next()?;
        if is_presentation_action(ty) {
            return None;
        }
        if !ty.starts_with("Act46Side") {
            return None;
        }
        Some((|| {
            let kind = match ty {
                "Act46SideAddAreaSP" => ActionKind::AddSp {
                    key: text(v, "_valueKey")?,
                    value: integer(v, "_value")?,
                },
                "Act46SideAreaExpandOrReset" => ActionKind::Expand {
                    expand: boolean(v, "_expand")?,
                },
                "Act46SideAssignAvalancheAreaIndexToBB" => ActionKind::AssignIndex {
                    key: text(v, "_blackboardKey")?,
                },
                "Act46SideAvalancheForCharacterFromOutside" => ActionKind::Outside,
                "Act46SideBanAreaSkill" => ActionKind::Ban {
                    ban: boolean(v, "_isBan")?,
                },
                "Act46SideIsInAvalancheArea" => ActionKind::IsArea,
                "Act46SideOnBlockChanged" => ActionKind::Block {
                    activate: boolean(v, "_isActivate")?,
                },
                "Act46SideOnEnemyInteractWithAvalancheArea" => ActionKind::EnemyInteract {
                    key: text(v, "_areaIndexKey")?,
                    enter: boolean(v, "_isEnter")?,
                },
                "Act46SideRebuildNpcRoute" => ActionKind::RebuildNpc,
                "Act46SideTriggerAvalanche" => ActionKind::Trigger,
                _ => return Err(format!("Act46 gameplay action {ty}: no gameplay method")),
            };
            Ok(Self {
                target_type: text(v, "_targetType")?,
                source_type: if matches!(kind, ActionKind::Outside) {
                    Some(text(v, "_sourceType")?)
                } else {
                    None
                },
                kind,
                initial: BTreeMap::new(),
            })
        })())
    }
    pub fn bind_inputs(&mut self, bb: &dyn Fn(&str) -> Option<f64>) {
        let key = match &self.kind {
            ActionKind::AddSp { key, .. } | ActionKind::EnemyInteract { key, .. } => Some(key),
            _ => None,
        };
        if let Some(key) = key {
            if let Some(value) = bb(key) {
                self.initial.insert(key.clone(), value as f32);
            }
        }
    }
    pub fn execute<H: Host>(
        &self,
        state: &mut State,
        host: &mut H,
        target: Option<Uid>,
        source: Option<Uid>,
        bb: &mut BTreeMap<String, f32>,
    ) -> Result<bool> {
        let Some(uid) = target else {
            return Ok(false);
        };
        let Some(u) = host.unit(uid)? else {
            return Ok(false);
        };
        let p = || Ok::<Cell, String>(u.grid_position);
        match &self.kind {
            ActionKind::AddSp { key, value } => state.add_sp(
                host,
                p()?,
                bb.get(key)
                    .map_or(*value, |v| crate::g3f::pc_blackboard_int(*v)),
            ),
            ActionKind::Expand { expand } => {
                if *expand {
                    state.expand(host, p()?)?;
                } else {
                    state.reset(host, p()?)?;
                }
                Ok(true)
            }
            ActionKind::AssignIndex { key } => {
                if key.is_empty() {
                    return Ok(false);
                }
                bb.insert(key.clone(), state.area_index(p()?) as f32);
                Ok(true)
            }
            ActionKind::Outside => {
                let Some(s) = source else {
                    return Ok(false);
                };
                let Some(s) = host.unit(s)? else {
                    return Ok(false);
                };
                state.avalanche_from_outside(host, uid, s.direction)
            }
            ActionKind::Ban { ban } => state.ban_skill(host, p()?, *ban),
            ActionKind::IsArea => Ok(state.is_avalanche_area(p()?)),
            ActionKind::Block { activate } => {
                state.block_changed(host, uid, *activate)?;
                Ok(true)
            }
            ActionKind::EnemyInteract { key, enter } => {
                if u.kind != UnitKind::Enemy {
                    return Ok(false);
                }
                state.enemy_interact(
                    host,
                    uid,
                    *enter,
                    bb.get(key)
                        .map_or(-1, |v| crate::g3f::pc_blackboard_int(*v)),
                )?;
                Ok(true)
            }
            ActionKind::RebuildNpc => {
                if u.kind != UnitKind::Enemy {
                    return Ok(false);
                }
                state.rebuild_npc_route(host, uid)
            }
            ActionKind::Trigger => {
                state.trigger(host, p()?)?;
                Ok(true)
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Fake {
        units: BTreeMap<Uid, Unit>,
        tiles: BTreeMap<Grid, Tile>,
        events: Vec<(Uid, String)>,
        sp: Vec<(Uid, Fp)>,
        push: Vec<Uid>,
        rebuilt: Vec<(Uid, Rebuild)>,
    }
    impl Host for Fake {
        fn unit(&mut self, u: Uid) -> Result<Option<Unit>> {
            Ok(self.units.get(&u).cloned())
        }
        fn tile(&mut self, p: Cell) -> Result<Option<Tile>> {
            Ok(self.tiles.get(&grid(p)).cloned())
        }
        fn env_changed(&mut self, u: Uid, s: &str) -> Result<()> {
            self.events.push((u, s.into()));
            Ok(())
        }
        fn apply_sp(&mut self, u: Uid, n: Fp) -> Result<bool> {
            self.sp.push((u, n));
            Ok(true)
        }
        fn avalanche_push(&mut self, u: Uid, _: i32, _: i32) -> Result<()> {
            self.push.push(u);
            Ok(())
        }
        fn rebuild_character(
            &mut self,
            u: Uid,
            r: Rebuild,
            _: &BTreeMap<String, f32>,
        ) -> Result<Option<Uid>> {
            self.rebuilt.push((u, r));
            Ok(Some(u + 100))
        }
        fn reassign_npc_route(&mut self, _: Uid, _: Cell) -> Result<bool> {
            Ok(true)
        }
    }
    fn p(col: i32) -> Cell {
        Cell { row: 0, col }
    }
    fn unit(id: &str, col: i32, kind: UnitKind, profession: u32) -> Unit {
        Unit {
            id: id.into(),
            kind,
            valid: true,
            alive: true,
            grid_position: p(col),
            root_tile: Some(p(col)),
            direction: 0,
            profession,
            mode: 0,
            last_finish_reason: 0,
            trap_category: 1,
            hp_ratio: Fp::from_ratio(3, 4),
            sp_ratio: Fp::from_ratio(1, 3),
            skill: Skill::Recovering,
            motion: 0,
            mass_level: Fp::from_data(2.75),
        }
    }
    fn setup(width: i32) -> (State, Fake) {
        // Test direction order is an explicit input, independent of snapshots.
        let mut s = State::from_asset(
            "env_037_act46side",
            width,
            1,
            BTreeMap::new(),
            vec![
                Cell { row: 0, col: 1 },
                Cell { row: 1, col: 0 },
                Cell { row: 0, col: -1 },
                Cell { row: -1, col: 0 },
            ],
        )
        .unwrap()
        .unwrap();
        s.init_map((0..width).map(|col| {
            (
                p(col),
                BTreeMap::from([
                    ("avalanche_index".into(), 1.0_f32),
                    (
                        "avalanche_state".into(),
                        if col < 3 { 2.0_f32 } else { 0.0_f32 },
                    ),
                ]),
            )
        }))
        .unwrap();
        let mut h = Fake::default();
        for col in 0..width {
            h.tiles.insert(
                (0, col),
                Tile {
                    buildable_type: 1,
                    character: None,
                    characters: vec![],
                    enemies: vec![],
                },
            );
        }
        h.units
            .insert(1, unit("trap_265_xdice1", 0, UnitKind::Trap, 0x100));
        s.born(&mut h, 1).unwrap();
        s.game_start();
        (s, h)
    }
    #[test]
    fn source_chain_frees_farthest_tile_and_passes_saved_ratios_to_real_rebuild_host() {
        let (mut s, mut h) = setup(5);
        for (uid, col) in [(10, 1), (11, 2)] {
            h.units
                .insert(uid, unit("char", col, UnitKind::Character, 1));
            h.tiles.get_mut(&(0, col)).unwrap().character = Some(uid);
            s.born(&mut h, uid).unwrap();
        }
        h.events.clear();
        s.trigger(&mut h, p(0)).unwrap();
        assert_eq!(
            h.rebuilt
                .iter()
                .map(|(u, r)| (*u, r.destination.col))
                .collect::<Vec<_>>(),
            [(11, 3), (10, 2)]
        );
        assert!(
            h.rebuilt
                .iter()
                .all(|(_, r)| r.hp_ratio == Fp::from_ratio(3, 4)
                    && r.sp_ratio == Fp::from_ratio(1, 3))
        );
        // Native success is addressed to old Character, not newly rebuilt UID.
        assert_eq!(
            h.events,
            [
                (11, "character_avalanche_success".into()),
                (10, "character_avalanche_success".into())
            ]
        );
    }
    #[test]
    fn protected_characters_and_enemies_skip_avalanche_until_all_blocker_counts_removed() {
        let (mut s, mut h) = setup(5);
        h.units.insert(10, unit("char", 2, UnitKind::Character, 1));
        s.born(&mut h, 10).unwrap();
        h.units.insert(20, unit("enemy", 2, UnitKind::Enemy, 0));
        s.enemy_interact(&mut h, 20, true, 1).unwrap();
        h.units
            .insert(30, unit("blocker", 1, UnitKind::Trap, 0x100));
        s.block_changed(&mut h, 30, true).unwrap();
        s.block_changed(&mut h, 30, true).unwrap();
        assert_eq!(s.areas[&1].protected[&(0, 2)], 2);
        s.block_changed(&mut h, 30, false).unwrap();
        assert_eq!(s.areas[&1].protected[&(0, 2)], 1);
        h.events.clear();
        s.trigger(&mut h, p(0)).unwrap();
        assert!(h.events.is_empty());
        assert!(h.rebuilt.is_empty());
        assert!(h.push.is_empty());
        s.block_changed(&mut h, 30, false).unwrap();
        s.trigger(&mut h, p(0)).unwrap();
        assert!(h.push.contains(&20));
        assert_eq!(h.rebuilt[0].0, 10);
    }
    #[test]
    fn expansion_refreshes_occupants_and_reset_restores_zero_not_uninitialized() {
        let (mut s, mut h) = setup(5);
        h.units.insert(10, unit("char", 3, UnitKind::Character, 1));
        h.tiles.get_mut(&(0, 3)).unwrap().characters.push(10);
        h.tiles.get_mut(&(0, 3)).unwrap().enemies.push(20);
        assert_eq!(s.area_index(p(3)), -1);
        s.expand(&mut h, p(0)).unwrap();
        assert_eq!(s.area_index(p(3)), 1);
        assert_eq!(s.grid_data(p(3)).unwrap().state, 1);
        assert_eq!(s.areas[&1].characters.values(), [10]);
        assert_eq!(s.areas[&1].enemies.values(), [20]);
        s.reset(&mut h, p(0)).unwrap();
        assert_eq!(s.grid_data(p(3)).unwrap().state, 0);
        assert_eq!(s.grid_data(p(2)).unwrap().state, 2);
        assert!(s.areas[&1].characters.values().is_empty());
        assert!(s.areas[&1].enemies.values().is_empty());
    }
    #[test]
    fn enemy_entry_uses_truncated_mass_level_each_callback_and_respects_flight_and_skill() {
        let (mut s, mut h) = setup(5);
        h.units.insert(20, unit("enemy", 2, UnitKind::Enemy, 0));
        s.enemy_interact(&mut h, 20, true, 1).unwrap();
        s.enemy_interact(&mut h, 20, true, 1).unwrap();
        assert_eq!(h.sp, [(1, Fp::from_int(2)), (1, Fp::from_int(2))]);
        h.units.get_mut(&20).unwrap().motion = 1;
        s.enemy_interact(&mut h, 20, true, 1).unwrap();
        assert_eq!(h.sp.len(), 2);
        h.units.get_mut(&1).unwrap().skill = Skill::Absent;
        assert!(s.add_sp(&mut h, p(0), -1).unwrap());
        assert_eq!(h.sp.len(), 2);
        assert!(!s.add_sp(&mut h, p(4), -1).unwrap());
    }
    #[test]
    fn original_single_reaches_manager_tile_and_action_integer_reads() {
        let (base, mut host) = setup(5);
        let key = base.config.char_sp_key.clone();
        let mut state = State::new(
            base.config.clone(),
            5,
            1,
            BTreeMap::from([(key, -1e-12_f32)]),
            base.directions.clone(),
        )
        .unwrap();
        assert_eq!(state.char_sp, -1);
        state
            .init_map([(
                p(0),
                BTreeMap::from([
                    ("check_point_index".into(), -1e-12_f32),
                    ("avalanche_index".into(), 1.75_f32),
                    ("avalanche_state".into(), -1e-12_f32),
                ]),
            )])
            .unwrap();
        assert!(state.check_points.is_empty());
        assert_eq!(state.grid_data(p(0)).unwrap().index, 1);
        assert_eq!(state.grid_data(p(0)).unwrap().state, -1);

        let mut state = base;
        state.char_sp = 7;
        let mut action = Action {
            target_type: "TARGET".into(),
            source_type: None,
            kind: ActionKind::AddSp {
                key: "amount".into(),
                value: 3,
            },
            initial: BTreeMap::new(),
        };
        action.bind_inputs(&|_| Some(-1e-12));
        assert_eq!(action.initial["amount"].to_bits(), (-1e-12_f32).to_bits());
        let mut bb = action.initial.clone();
        assert!(action
            .execute(&mut state, &mut host, Some(1), None, &mut bb)
            .unwrap());
        // A negative GetInt selects the manager default; FP quantization would
        // turn this original Single into zero and incorrectly apply zero SP.
        assert_eq!(host.sp, [(1, Fp::from_int(7))]);
    }

    #[test]
    fn native_set_reuses_removed_slot_without_sorting_identity() {
        let mut s = Slots::default();
        s.insert(9);
        s.insert(3);
        s.insert(8);
        s.remove(&3);
        s.insert(2);
        assert_eq!(s.values(), [9, 2, 8]);
        for id in [9, 2, 8] {
            s.remove(&id);
        }
        s.insert(7);
        s.insert(4);
        assert_eq!(s.values(), [7, 4]);
    }
}
