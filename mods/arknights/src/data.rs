//! Reads gamedata directly (`references/ArknightsGameResource/gamedata`) and
//! compiles it into typed, string-free runtime content. Strings exist only
//! here, at load time; the tick loop works on indices.

use crate::backend::Mech;
use crate::fp::Fp;
use crate::snapshot::{Snapshot, SquadChar};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[path="rune_global.rs"]
pub(crate) mod rune_global;

pub const BUNDLE_SCHEMA: &str = "arknights.game-data.v1";

/// Acquisition only: every source feeds the same Value -> typed-content compiler.
enum DataSource {
    Directory(PathBuf),
    Memory(std::sync::Arc<serde_json::Map<String,Value>>),
}
impl DataSource {
    fn read(&self,key:&str)->Result<Value,String>{
        let _profile = crate::startup_profile::span(key);
        match self {
            Self::Directory(root)=>read_json(&root.join(key)),
            Self::Memory(tables)=>tables.get(key).cloned().ok_or_else(||format!("memory table missing: {key}")),
        }
    }
}

pub struct GameData {
    source: DataSource,
    pub root: PathBuf,
    pub character_table: Value,
    range_table: Value,
    pub skill_table: Value,
    /// `buff_table.json` (BuffData by key).
    pub buff_table: Value,
    enemy_db: HashMap<String, Value>,
    /// enemy_handbook_table abilityList texts (tags stripped) by enemy id.
    pub enemy_abilities: HashMap<String, Vec<String>>,
    /// Loaded only for snapshots that select an equipment instance.
    equipment_tables: std::sync::OnceLock<Result<crate::equipment_data::Tables, String>>,
    /// Optional declarative profiles for original/custom datasets (empty for external game tables).
    pub custom_profiles: std::sync::Arc<crate::custom_profiles::CustomProfiles>,
}

/// Parsed level files kept for the process: `m1run --run-set` runs hundreds of
/// battles over a few hundred levels. Read-only after parsing; bounded FIFO.
fn level_json(path: &Path) -> Result<std::sync::Arc<Value>, String> {
    use std::sync::{Arc, Mutex, OnceLock};
    type Cache = (HashMap<PathBuf, Arc<Value>>, std::collections::VecDeque<PathBuf>);
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    const KEEP: usize = 48;
    let cache = CACHE.get_or_init(Default::default);
    if let Some(v) = cache.lock().unwrap_or_else(|e| e.into_inner()).0.get(path) {
        return Ok(v.clone());
    }
    let value = Arc::new(read_json(path)?);
    let mut c = cache.lock().unwrap_or_else(|e| e.into_inner());
    if c.0.insert(path.to_path_buf(), value.clone()).is_none() {
        c.1.push_back(path.to_path_buf());
        while c.1.len() > KEEP {
            if let Some(old) = c.1.pop_front() {
                c.0.remove(&old);
            }
        }
    }
    Ok(value)
}

thread_local! {
    /// Scan entry only (`m1run --run-set` job `level_patch`,
    /// scripts/m1_a7_sweep.py): the level JSON this thread's battle reads in
    /// place of the file, set for one job by `with_level_override`.
    static LEVEL_OVERRIDE: std::cell::RefCell<Option<(String, std::sync::Arc<Value>)>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` with `level_id` resolving to `raw` on this thread (scan entry:
/// a base level with its spawn table / routes replaced; the map is the file's).
pub fn with_level_override<R>(level_id: &str, raw: Value, f: impl FnOnce() -> R) -> R {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            LEVEL_OVERRIDE.with(|o| *o.borrow_mut() = None);
        }
    }
    LEVEL_OVERRIDE.with(|o| *o.borrow_mut() = Some((level_id.to_string(), std::sync::Arc::new(raw))));
    let _reset = Reset;
    f()
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

impl GameData {
    pub fn load(root: &Path) -> Result<Self, String> {
        Self::from_source(DataSource::Directory(root.to_path_buf()))
    }

    pub fn load_embedded_mini() -> Result<Self, String> {
        crate::mini_demo::load_embedded_mini()
    }

    pub fn load_or_mini(path: Option<&Path>) -> Result<Self, String> {
        crate::mini_demo::load_or_mini(path)
    }

    pub fn from_tables(tables:serde_json::Map<String,Value>)->Result<Self,String>{
        Self::from_source(DataSource::Memory(std::sync::Arc::new(tables)))
    }

    pub fn from_bundle_json(text:&str)->Result<Self,String>{
        let mut bundle:Value={let _profile=crate::startup_profile::span("bundle JSON parse"); serde_json::from_str(text).map_err(|e|format!("data package JSON: {e}"))?};
        if bundle["schema"]!=BUNDLE_SCHEMA {return Err(format!("unsupported data package schema: {}",bundle["schema"]));}
        let tables=bundle.get_mut("tables").and_then(Value::as_object_mut).map(std::mem::take).ok_or("data package tables must be an object")?;
        Self::from_tables(tables)
    }

    pub fn read_table(&self,key:&str)->Result<Value,String>{self.source.read(key)}

    /// The level JSON a battle reads (file, or this thread's scan override).
    pub fn level_raw(&self,level_id:&str)->Result<std::sync::Arc<Value>,String>{self.level_json(level_id)}

    fn level_json(&self,level_id:&str)->Result<std::sync::Arc<Value>,String>{
        if let Some(v)=LEVEL_OVERRIDE.with(|o|o.borrow().as_ref().filter(|(id,_)|id.eq_ignore_ascii_case(level_id)).map(|(_,v)|v.clone())){
            return Ok(v);
        }
        match &self.source {
            DataSource::Directory(_)=>level_json(&self.level_path(level_id)),
            DataSource::Memory(_)=>self.read_table(&format!("levels/{}.json",level_id.to_lowercase())).map(std::sync::Arc::new),
        }
    }

    fn from_source(source:DataSource)->Result<Self,String>{
        let root=match &source {DataSource::Directory(root)=>root.clone(),DataSource::Memory(_)=>PathBuf::from("<memory>")};
        let enemy = source.read("levels/enemydata/enemy_database.json")?;
        let enemy_index_profile = crate::startup_profile::span("enemy database index");
        let mut enemy_db = HashMap::new();
        for e in enemy["enemies"].as_array().ok_or("enemy_database.enemies")? {
            enemy_db.insert(e["key"].as_str().unwrap_or_default().to_string(), e["value"].clone());
        }
        drop(enemy_index_profile);
        let hb = source.read("excel/enemy_handbook_table.json")?;
        let handbook_profile = crate::startup_profile::span("enemy handbook index/render");
        let hbe = if hb.get("enemyData").is_some() { &hb["enemyData"] } else { &hb };
        let mut enemy_abilities = HashMap::new();
        for (k, v) in hbe.as_object().into_iter().flatten() {
            let list: Vec<String> = v["abilityList"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a["text"].as_str())
                .map(|t| crate::skill::render(t, &Default::default()).0)
                .collect();
            enemy_abilities.insert(k.clone(), list);
        }
        drop(handbook_profile);
        let custom_profiles = match source.read("custom_profiles.json") {
            Ok(v) => std::sync::Arc::new(crate::custom_profiles::CustomProfiles::from_value(v)?),
            Err(_) => std::sync::Arc::new(crate::custom_profiles::CustomProfiles::default()),
        };
        Ok(Self {
            root,
            character_table: source.read("excel/character_table.json")?,
            range_table: source.read("excel/range_table.json")?,
            skill_table: source.read("excel/skill_table.json")?,
            buff_table: source.read("buff_table.json")?,
            source,
            enemy_db,
            enemy_abilities,
            equipment_tables: std::sync::OnceLock::new(),
            custom_profiles,
        })
    }

    /// `roguelike_topic_table.json`, read on demand (census / case generation only).
    /// C8: range_table grids (row, col) of `id`.
    pub fn range_grids(&self, id: &str) -> Option<Vec<(i32, i32)>> {
        let g = self.range_table.get(id)?["grids"].as_array()?;
        Some(g.iter().map(|x| (x["row"].as_i64().unwrap_or(0) as i32, x["col"].as_i64().unwrap_or(0) as i32)).collect())
    }

    pub(crate) fn range_direction(&self, id: &str) -> Option<i64> {
        self.range_table.get(id)?["direction"].as_i64()
    }

    pub fn roguelike_topic_table(&self) -> Result<Value, String> {
        self.read_table("excel/roguelike_topic_table.json")
    }

    pub fn level_path(&self, level_id: &str) -> PathBuf {
        // scripts/arknights_rogue_sample.py level_path: levels/<levelId lower>.json
        self.root.join("levels").join(format!("{}.json", level_id.to_lowercase()))
    }
}

// ------------------------------------------------------------------ level ---

pub use td_core::data::{
    Action, BlockedEdge, Cell, Checkpoint, DamageType, Fragment, LevelOptions, Route, TileKind,
    Wave,
};

#[derive(Clone, Debug)]
pub struct Tile {
    pub key: String,
    pub kind: TileKind,
    pub height_type: i64,
    pub buildable: i64,
    pub advanced_buildable_mask: i64,
    pub passable_mask: i64,
    pub player_side_mask: i64,
    /// Native Options seed/origin; current numeric fields remain shared above.
    pub native_options: Option<crate::tile_options::State>,
    /// Original per-cell TileData blackboard, retained for tile effects.
    pub blackboard: Vec<(String, f64, Option<String>)>,
}

impl Tile {
    /// [STUB BuildableType.ALL] ALL(3) permits both melee(1) and ranged(2).
    /// Keep the independent advanced build mask on its ordinary check path.
    pub fn permits_position(&self, melee: bool) -> bool {
        self.buildable == 3 || self.buildable == if melee { 1 } else { 2 }
    }

    pub fn walkable(&self) -> bool {
        self.passable_mask & 1 != 0
    }

        /// Native SPFA uses tile_path_cost::move_cost: original virtual dispatch
    /// and Options.obstacleLike rather than this TileKind/constant bridge.
    pub fn move_cost(&self) -> i64 {
        if self.kind == TileKind::Hole {
            1_000_000
        } else {
            1
        }
    }
}



#[derive(Clone, Debug)]
pub struct EnemyTemplate {
    /// Authored root Collider2D shape, validated again at actual spawn.
    pub root_geometry: Result<crate::enemy_root_geometry::Geometry,String>,
    /// Rune-produced DynamicAbilityData, rebound whenever the template compiles.
    pub rune_dynamic_abilities: Vec<Value>,
    /// Native data operand for shared push/pull force tiers.
    pub mass_level: i64,
    /// Original AttributesData.disarmedCombatImmune, including DB-level
    /// inheritance and overwrittenData. Applied as a native flag31 counter.
    pub combat_disarm_immune: bool,
    pub not_count_in_total: bool,
    pub key: String,
    /// C12-E: the prefab the unit is built from -- the computed `prefabKey`
    /// (DB levels <= N, then overwrittenData; `EnemyDB.TryGet`
    /// through ApplyDefinedData) when the bindings have that prefab, else
    /// `key`. C1-C11 looked every prefab up by `key`, so a `_b` / `#1`
    /// variant (`overwrittenData.prefabKey`) ran without its prefab objects.
    pub prefab: String,
    pub name: String,
    /// Enemy.get_enemyTags: EnemyData.enemyTags.
    pub filter_tags: Vec<String>,
    pub max_hp: Fp,
    pub atk: Fp,
    pub def: Fp,
    pub res: Fp,
    pub move_speed: Fp,
    pub attack_speed: Fp,
    pub base_attack_time: Fp,
    /// The block volume one blocker spends on this enemy: Enemy.get_blockVolume
    ///  = prefab `_blockVolume` (enemy_side::native_block_volume);
    /// the blockCnt attribute only when the prefab is not extracted
    /// (`block_volume_known` false, refused at spawn).
    pub block_cost: i64,
    /// Review round 1: the enemy attribute blockCnt (BlockCnt attribute).
    pub block_cnt: i64,
    pub block_volume_known: bool,
    pub apply_way: i64,
    pub motion: i64,
    pub range_radius: Fp,
    /// Native Enemy.defaultRangeRadius Single for ability Options only.
    /// Preserve the same picked input before FP conversion; absent stays unknown.
    pub native_ability_range_radius: Option<f32>,
    pub life_point_reduce: i64,
    pub taunt_level: Fp,
    pub hp_recovery: Fp,
    /// AttributesData.ctor: oneMinusStatusResistance starts at 1 (no enemy
    /// data field); roguelike EAttributeAdd rows fold into it before spawn
    /// (RoguelikeBattleManager.PreprocessEnemy ).
    pub one_minus_status_resistance: Fp,
    /// talentBlackboard (key, value, valueStr).
    pub talent_bb: Vec<(String, f64, Option<String>)>,
    /// Handbook ability texts (tags stripped).
    pub abilities: Vec<String>,
    /// Compiled talents (systems/talent.rs) and the keys left refused.
    pub talents: Vec<crate::systems::talent::TalentImpl>,
    pub talent_refused: Vec<String>,
    /// Talent families (lower case) a C2-C4 shape arm handled.
    pub talent_done: Vec<String>,
    /// C23: enemy keys the compiled summon nodes of this template name.
    pub summon_keys: Vec<String>,
    /// C5 component plan (`component.rs`).
    pub comp: crate::component::CompPlan,
    pub unblockable: bool,
    pub skill_count: usize,
    /// `levelType` (0 NORMAL, 1 ELITE, 2 BOSS) for relic selectors.
    pub level_type: i64,
    /// C4 normal-attack damage type from the prefab attack ability
    /// (backend `EnemyAttackDamageType`).
    pub attack_dtype: DamageType,
    /// C4 enemy skills: raw `skills`, compiled impls, refused prefabKeys.
    pub skills_raw: Vec<Value>,
    pub skills: Vec<crate::enemy_skill::EnemySkillImpl>,
    pub skill_refused: Vec<String>,
    /// Original component identities, row associations and explicit host gaps.
    pub skill_objects: Vec<crate::enemy_skill_objects::BoundSkillObject>,
    /// C21 (`8`): `enemyData.spData` (spType, maxSp, initSp,
    /// increment) as `Enemy._GenerateSpData` reads it (none ->
    /// the default SpData: no SP).
    pub sp_data: Option<EnemySpData>,
}

/// C21: `LevelData.EnemyData.ESpData` of an enemy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnemySpData {
    /// `SpType` bits (1 INCREASE_WITH_TIME, 2 INCREASE_WHEN_ATTACK,
    /// 4 INCREASE_WHEN_TAKEN_DAMAGE, 8 ALWAYS).
    pub sp_type: i64,
    pub max_sp: i64,
    pub init_sp: i64,
    pub increment: Fp,
}



#[derive(Clone, Debug)]
pub struct Level {
    /// BattleDataConverter level predefines.tokenCards, not field instances.
    pub token_card_data: Vec<Value>,
    /// Authored MapData for Rune.VerifySelf/VerifyMapTag; missing tags remain
    /// distinguishable from a native null array. Tiles use existing carriers.
    pub rune_map_data: Option<Value>,
    /// Native LevelData.globalBuffs, including timer/source options.
    pub global_buffs: Vec<Value>,
    /// Actual Rune objects retained as GlobalBuffData.source callback owners.
    pub(crate) global_runes: Vec<rune_global::Rune>,
    pub branches: Value,
    pub extra_routes: Value,
    pub opera_config: Option<String>,
    pub level_id: String,
    pub map_random_seed: Option<i32>,
    /// Difficulty-selected original Character RuneData, consumed before creation.
    pub character_runes: Vec<Value>,
    pub level_runes: Vec<Value>,
    /// Original LGlobalEnvSystem inputs for the selected difficulty.
    pub global_env_runes: Vec<Value>,
    pub width: i32,
    pub height: i32,
    /// Indexed `row * width + col`, row 0 at the bottom (`map[H-1-row]`).
    pub tiles: Vec<Tile>,
    pub blocked_edges: Vec<BlockedEdge>,
    pub routes: Vec<Option<Route>>,
    pub waves: Vec<Wave>,
    pub options: LevelOptions,
    pub enemies: Vec<EnemyTemplate>,
    /// Load-time refusals (mechanism, detail) that apply to the whole level.
    pub load_refusals: Vec<(Mech, String)>,
    /// C14: the level's non-hidden `predefines` (characterInsts, then
    /// tokenInsts: `BattleController._LoadPredefinedData` order).
    pub predefined: Vec<PredefinedInst>,
    /// K4: `level_enemy_replace` runes of the difficulty, (key, value)
    /// (`LEnemyKeyReplace.PreprocessLevelData` ); applied by
    /// `Battle::new_with` under `4`, else refused.
    pub enemy_replace: Vec<(String, String)>,
    /// Known original Scheduler EnemyData keyInLevel -> template index.
    /// All declared entries are visible, independent of compiled node keys;
    /// unproduced inline/runtime-extra sources remain unresolved.
    pub summon_index: Vec<(String, usize)>,
}

/// C25: one `enemy_attribute_mul` rune: the RuneData selector enemy filters
/// read from its blackboard and its attribute multipliers.
#[derive(Clone, Debug, Default)]
pub(crate) struct RuneMul {
    include: Option<Vec<String>>,
    exclude: Option<Vec<String>>,
    mul: HashMap<String, Fp>,
    native_filters: bool,
    map_accepts: Option<bool>,
}
impl RuneMul {
    pub(crate) fn matches(&self,id:&str)->Result<bool,String>{
        if self.map_accepts==Some(false){return Ok(false);}
        // Rune.Verify(Enemy) reads keyInLevel, then the SAME
        // ContainsItem(ignoreCase=true) as Character.Verify.
        let contains=|ids:&[String]| if self.native_filters {crate::rune_filters::contains_item(ids,id)}
            // 假设： e69f5a41 compatibility identity projection.
            else{Ok(ids.iter().any(|v|v==id))};
        if let Some(ids)=&self.include{if !contains(ids)?{return Ok(false);}}
        if let Some(ids)=&self.exclude{if contains(ids)?{return Ok(false);}}
        Ok(true)
    }
}

/// Same RuneData/38 filter producer as the Character Rune compiler.
/// This preserves the existing six-attribute Enemy contract, not all Rune.Verify.
pub(crate) fn compile_enemy_rune(rune:&Value)->Result<RuneMul,String>{compile_enemy_rune_in_map(rune,None)}
pub(crate) fn compile_enemy_rune_in_map(rune:&Value,map:Option<&Value>)->Result<RuneMul,String>{
    let board=rune["blackboard"].as_array().ok_or("enemy Rune blackboard source missing")?;
    for key in crate::rune_filters::MASK_KEYS{
        if crate::rune_filters::try_string(Some(board),key)?.is_some(){
            return Err(format!("enemy Rune selector {key}: additional enum mask Host unresolved"));
        }
    }
    let mut filters=crate::rune_filters::Filters::default();filters.populate(Some(board))?;
    for (i,values) in filters.lists.iter().enumerate(){
        if i!=2 && i!=3 && !(i==12 && crate::rune_map_tags::enabled()) && values.is_some(){return Err(format!("enemy Rune selector {}: consumer Host unresolved",crate::rune_filters::KEYS[i]));}
    }
    let mut result=RuneMul{include:filters.lists[2].take(),exclude:filters.lists[3].take(),native_filters:true,..Default::default()};
    if crate::rune_map_tags::enabled(){result.map_accepts=Some(crate::rune_map_tags::from_rune(rune,map)?);}
    for row in board {
        let key=row["key"].as_str().ok_or("enemy Rune blackboard key source missing")?;
        //  visits attribute metadata, so selector keys are not numeric
        // attribute requests, even when their valueStr is null or empty.
        if crate::rune_filters::is_filter_key(key) || crate::rune_filters::MASK_KEYS.iter().any(|v|v.eq_ignore_ascii_case(key)){continue;}
        if !matches!(key,"max_hp"|"atk"|"def"|"magic_resistance"|"move_speed"|"attack_speed"){
            return Err(format!("enemy Rune numeric/alias field {key}: attribute consumer Host unresolved"));
        }
        if row["valueStr"].as_str().is_some_and(|s|!s.is_empty()){return Err(format!("enemy Rune attribute {key}: numeric string Host unresolved"));}
        let value=row["value"].as_f64().filter(|v|v.is_finite()&&(*v as f32).is_finite()).ok_or_else(||format!("enemy Rune attribute {key}: numeric source missing/invalid"))?;
        if result.mul.insert(key.into(),Fp::from_data(value)).is_some(){return Err(format!("enemy Rune duplicate attribute {key}: lookup Host unresolved"));}
    }
    Ok(result)
}

/// C14: one non-hidden `predefines` entry (`LevelData.PredefinedData`
/// inst).
#[derive(Clone, Debug)]
pub struct PredefinedInst {
    pub alias: String,
    pub hidden: bool,
    pub raw: Value,
    pub key: String,
    pub cell: Cell,
    /// Native `SharedConsts.Direction` (0 UP, 1 RIGHT, 2 DOWN, 3 LEFT).
    pub direction: i64,
    pub level: i64,
    pub phase: usize,
    pub potential_rank: i64,
    pub skill_index: i64,
    pub main_skill_lvl: i64,
    /// From `tokenInsts` (BattleFactory.CreateToken) vs `characterInsts`.
    pub token: bool,
    /// Set by `predefined::plan`: the unit is on the field (its tile is
    /// occupied for deployment).
    pub executed: bool,
    /// Runtime result of compiling this declaration, including hidden ones.
    pub creation_refusal: Option<String>,
}

fn fp(v: &Value) -> Fp {
    Fp::from_data(v.as_f64().unwrap_or(0.0))
}

fn cell(v: &Value) -> Cell {
    Cell { row: v["row"].as_i64().unwrap_or(0) as i32, col: v["col"].as_i64().unwrap_or(0) as i32 }
}

fn opt_str(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_string)
}

fn difficulty_bit(d: &str) -> i64 {
    match d {
        "NORMAL" => 1,
        "FOUR_STAR" => 2,
        "EASY" => 4,
        "SIX_STAR" => 8,
        _ => 0,
    }
}

/// PC91 CreateFromLegacy2573240 -> Rune.Initd82f90 -> InitIfNot25733f0,
/// VerifySelfd84660 -> OnPreprocessFinishedd78be0 -> PreprocessLevelDatad79080.
/// Retain the actual Rune callback owner alongside its copied GlobalBuffData.
fn append_env_global_buff_new(rune:&Value,map:Option<&Value>,rows:&mut Vec<Value>,sources:&mut Vec<rune_global::Rune>)->Result<(),String> {
    let source=rune_global::Rune::create_legacy(rune,map,sources.len())
        .map_err(|why|format!("env_gbuff_new: {why}"))?;
    if source.valid {
        if let Some(data)=&source.global_data {rows.push(data.clone());}
    }
    sources.push(source);
    Ok(())
}

impl Level {
    pub fn tile(&self, c: Cell) -> Option<&Tile> {
        if c.row < 0 || c.col < 0 || c.row >= self.height || c.col >= self.width {
            return None;
        }
        self.tiles.get((c.row * self.width + c.col) as usize)
    }

    pub fn load(data: &GameData, snap: &Snapshot) -> Result<Level, String> {
        let level_id = snap.effective_level_id().to_string();
        let raw = data.level_json(&level_id)?;
        let raw: &Value = &raw;
        let mut load_refusals = Vec::new();
        let o = &raw["options"];
        let options = LevelOptions {
            reachable_check_ignore_start_tile: raw["options"]["reachableCheckIgnoreStartTile"].as_bool().unwrap_or(false),
            character_limit: o["characterLimit"].as_i64().unwrap_or(8),
            max_life_point: o["maxLifePoint"].as_i64().unwrap_or(3),
            initial_cost: o["initialCost"].as_i64().unwrap_or(10),
            max_cost: o["maxCost"].as_i64().unwrap_or(99),
            cost_increase_time: fp(&o["costIncreaseTime"]),
            move_multiplier: fp(&o["moveMultiplier"]),
            steering_enabled: o["steeringEnabled"].as_bool().unwrap_or(false),
            max_play_time: Fp::from_data(o["maxPlayTime"].as_f64().unwrap_or(0.0)),
        };
        // C6: steeringEnabled selects the MoveController branch
        // (systems/movement.rs, steering.rs); it is no longer a refusal.

        // map
        let md = &raw["mapData"];
        let rows = md["map"].as_array().ok_or("mapData.map")?;
        let height = rows.len() as i32;
        let width = rows.first().and_then(|r| r.as_array()).map(|r| r.len()).unwrap_or(0) as i32;
        let tile_defs = md["tiles"].as_array().ok_or("mapData.tiles")?;
        let mut tiles = Vec::with_capacity((width * height) as usize);
        let mut unsupported = std::collections::BTreeSet::new();
        for row in 0..height {
            let map_row = rows[(height - 1 - row) as usize].as_array().ok_or("map row")?;
            for col in 0..width {
                let idx = map_row[col as usize].as_u64().unwrap_or(0) as usize;
                let t = &tile_defs[idx];
                let key = t["tileKey"].as_str().unwrap_or("").to_string();
                let kind = classify_tile_key(&key);
                if kind == TileKind::Unsupported {
                    unsupported.insert(key.clone());
                }
                // TileData.ctor L25-26: omitted buildable/passable=3, advanced=1.
                tiles.push(Tile {
                    key,
                    kind,
                    native_options: crate::tile_options::State::seed(t),
                    height_type: t["heightType"].as_i64().unwrap_or(0),
                    buildable: t["buildableType"].as_i64().unwrap_or(if t.get("buildableType").is_none() {3} else {0}),
                    advanced_buildable_mask: t["advancedBuildableMask"].as_i64().unwrap_or(1),
                    passable_mask: t["passableMask"].as_i64().unwrap_or(if t.get("passableMask").is_none() {3} else {0}),
                    player_side_mask: t["playerSideMask"].as_i64().unwrap_or(0),
                    blackboard: t["blackboard"].as_array().into_iter().flatten().filter_map(|e| {
                        e["key"].as_str().map(|k| (k.to_string(), e["value"].as_f64().unwrap_or(0.0), e["valueStr"].as_str().map(str::to_string)))
                    }).collect(),
                });
            }
        }
        for k in unsupported {
            load_refusals.push((Mech::SpecialTiles, k));
        }

        // runes
        let dbit = difficulty_bit(&snap.difficulty);
        // Native CreateLegacyRune/_CreateInternal does not enqueue a Rune
        // for a proven registration miss. Every consumer below sees the
        // same source view; the original level data remains read-only.
        let rune_sources=crate::rune_class_registry::prepare_sources(
            raw["runes"].as_array().map(Vec::as_slice).unwrap_or(&[]),dbit,&mut load_refusals);
        let mut attr_mul: HashMap<String, Fp> = HashMap::new();
        // C25 (`1`): each enemy_attribute_mul rune with its
        // RuneData selector enemy filters (include, exclude, multipliers).
        let rune_filter = true;
        let mut rune_muls: Vec<RuneMul> = Vec::new();
        let mut enemy_replace: Vec<(String, String)> = Vec::new();
        for rune in rune_sources.iter() {
            let mask = rune["difficultyMask"].as_i64().unwrap_or(0);
            if mask & dbit == 0 {
                continue;
            }
            let key = rune["key"].as_str().unwrap_or("");
            // T11b: level runes `level_runes.rs::prepare` executes (they are

            // old load-time refusal stays.
            if matches!(key, "cbuff_max_cost" | "level_hidden_group_enable" | "level_hidden_group_disable" | "level_predefine_tokens_random_spawn_on_tile")
            {
                continue;
            }
            if key == "enemy_attribute_mul" {
                {}

                // shared native path above uses the verified static separator.
                let mut m = RuneMul::default();
                if crate::rune_map_tags::enabled(){m.map_accepts=Some(crate::rune_map_tags::from_rune(rune,raw.get("mapData"))?);}
                for bb in rune["blackboard"].as_array().into_iter().flatten() {
                    let k = bb["key"].as_str().unwrap_or("");
                    let list = || bb["valueStr"].as_str().unwrap_or("").split('|').filter(|s| !s.is_empty()).map(str::to_string).collect::<Vec<_>>();
                    if crate::rune_map_tags::enabled() && crate::rune_map_tags::is_key(k){continue;}
                    match k {
                        "enemy" => m.include = Some(list()),
                        "enemy_exclude" => m.exclude = Some(list()),
                        "enemy_level_type" | "action_hidden_group" | "filter_tag" | "filter_tag_exclude" | "char" | "char_exclude" | "skill" => {
                            load_refusals.push((Mech::RuneOther, format!("{key}[{k}]")));
                        }
                        _ => {
                            let e = m.mul.entry(k.to_string()).or_insert(Fp::ONE);
                            *e = e.mul(fp(&bb["value"]));
                        }
                    }
                }
                rune_muls.push(m);
            } else if crate::enemy_runes::supports(key) {
                // Shared enemy preprocessing runs after DB/overwrite merging,
                // before talent/skill/component compilation for every caller.
            } else if key == "enemy_attribute_mul" {
                for bb in rune["blackboard"].as_array().into_iter().flatten() {
                    let k = bb["key"].as_str().unwrap_or("").to_string();
                    let v = fp(&bb["value"]);
                    let e = attr_mul.entry(k).or_insert(Fp::ONE);
                    *e = e.mul(v);
                }
            } else if key == "env_gbuff_new" {
                // Handled with global_buffs below, including the unresolved
                // GlobalBuffData producer refusal ( L47-68).
            } else {
                if key == "level_enemy_replace" {
                    let bb = |k: &str| rune["blackboard"].as_array().into_iter().flatten().find(|b| b["key"].as_str() == Some(k)).and_then(|b| b["valueStr"].as_str()).unwrap_or("").to_string();
                    enemy_replace.push((bb("key"), bb("value")));
                }
                load_refusals.push((Mech::RuneOther, key.to_string()));
            }
        }

        // C7: predefined tokens / characters present from the start (not
        // hidden) are not modelled -> refused per characterKey instead of
        // silently absent. Hidden ones only appear through ACTIVATE_PREDEFINED
        // (refused when reached).
        let mut predefined = std::collections::BTreeSet::new();
        for k in ["tokenInsts", "characterInsts"] {
            for p in raw["predefines"][k].as_array().into_iter().flatten() {
                if p["hidden"].as_bool() != Some(true) {
                    predefined.insert(p["inst"]["characterKey"].as_str().unwrap_or("?").to_string());
                }
            }
        }
        for k in predefined {
            load_refusals.push((Mech::PredefinedToken, k));
        }
        // C14: the entries themselves (Battle::new_with executes the inert
        // ones and lifts their refusal, `2`).
        let mut predefined_insts = Vec::new();
        for (k, token) in [("characterInsts", false), ("tokenInsts", true)] {
            for p in raw["predefines"][k].as_array().into_iter().flatten() {
                let i = &p["inst"];
                predefined_insts.push(PredefinedInst {
                    alias: p["alias"].as_str().unwrap_or("").to_string(),
                    hidden: p["hidden"].as_bool().unwrap_or(false),
                    raw: p.clone(),
                    key: i["characterKey"].as_str().unwrap_or("?").to_string(),
                    cell: cell(&p["position"]),
                    direction: p["direction"].as_i64().unwrap_or(0),
                    level: i["level"].as_i64().unwrap_or(1),
                    phase: i["phase"].as_u64().unwrap_or(0) as usize,
                    potential_rank: i["potentialRank"].as_i64().unwrap_or(0),
                    skill_index: p["skillIndex"].as_i64().unwrap_or(-1),
                    main_skill_lvl: p["mainSkillLvl"].as_i64().unwrap_or(1),
                    token,
                    executed: false,
                    creation_refusal: None,
                });
            }
        }

        // enemies
        // C25: the multipliers of the runes Rune.Verify(enemy, data)
        // passes for the key in level: enemyIdFilter set -> the key must be in it,
        // enemyIdExcludeFilter set -> it must not be (ContainsItem). Each rune
        // writes its product back on its own (ApplyChangesToAttributesMul ->
        // ApplyChangesToAttributes -> WriteAttributesField(FP)), in
        // RuneManager.PreprocessEnemy queue order: one priority, so
        // the later row runs first (enemy_runes.rs `prepare`).
        let mul_for = |id: &str| -> Result<Vec<HashMap<String, Fp>>,String> {
            let mut out = Vec::new();
            for m in rune_muls.iter().rev() {
                if m.matches(id)? {
                    out.push(m.mul.clone());
                }
            }
            Ok(out)
        };
        if let Err(reason)=crate::scheduler_enemy_data::validate_inline(&raw) {
            load_refusals.push((Mech::Component,reason));
        }
        let mut scheduler_enemy_sources=Vec::new();
        let mut scheduler_source_refusals=Vec::new();
        let mut enemies = Vec::new();
        let mut finish_enemy = |t: &mut EnemyTemplate| {
            crate::enemy_runes::prepare(t, &rune_sources, dbit, raw.get("mapData"), &mut load_refusals);
            if data.custom_profiles.enemy(&t.prefab).is_none() {
                compile_enemy(t);
            }
        };
        let mut enemy_index: HashMap<String, usize> = HashMap::new();
        for r in raw["enemyDbRefs"].as_array().into_iter().flatten() {
            let id = r["id"].as_str().unwrap_or("").to_string();
            let lvl = r["level"].as_i64().unwrap_or(0);
            let mut t = if r["useDb"].as_bool() == Some(false) {
                // The level carries the whole definition in overwrittenData.
                let own = Value::Array(vec![serde_json::json!({"level": 0, "enemyData": r["overwrittenData"].clone()})]);
                enemy_template_from(&own, &id, 0, &Value::Null, &mul_for(&id)?, &data.custom_profiles)?
            } else {
                enemy_template(data, &id, lvl, &r["overwrittenData"], &mul_for(&id)?)?
            };
            t.abilities = data.enemy_abilities.get(&id).cloned().unwrap_or_default();
            finish_enemy(&mut t);
            match crate::scheduler_enemy_data::ref_key(r) {
                Ok(key)=>scheduler_enemy_sources.push((key,enemies.len())),
                Err(reason)=>scheduler_source_refusals.push((Mech::Component,reason)),
            }
            enemy_index.insert(id, enemies.len());
            enemies.push(t);
        }
        // Scheduler.Init97e950 registers the original resolved references.
        // Capture this source view before separate asset-only preloads; those
        // cannot prove that Scheduler owns a data entry for the same key.
        // [STUB TakeExtraEnemy] Selected operator talents preload their
        // linked enemy asset before class indexes are assigned to operators.
        for sc in &snap.squad {
            let c=&data.character_table[&sc.char_id];
            for t in c["talents"].as_array().into_iter().flatten().filter_map(|t|crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank)) {
                let bb=crate::skill::blackboard(&t["blackboard"]);
                if bb.get("skill_index").is_some_and(|v|*v as usize!=sc.skill_index){continue;}
                for entry in t["blackboard"].as_array().into_iter().flatten().filter(|e|e["key"]=="take_extra_enemy_key"){
                    let key=entry["valueStr"].as_str().ok_or("TakeExtraEnemy missing asset key")?;
                    if enemy_index.contains_key(key){continue;}
                    let mut t=enemy_template(data,key,0,&Value::Null,&mul_for(key)?)?;
                    t.abilities=data.enemy_abilities.get(key).cloned().unwrap_or_default();finish_enemy(&mut t);
                    enemy_index.insert(key.into(),enemies.len());enemies.push(t);
                }
            }
        }
        // All summon callers query the same native data map. A node key,
        // relic key or parent's level is not an EnemyData producer. Missing
        // sources remain unresolved and the requesting runtime Host refuses;
        // never create an arbitrary DB level-0/parent-level replacement.
        load_refusals.extend(scheduler_source_refusals);
        let summon_index=crate::scheduler_enemy_data::bind(
            &mut enemies,&scheduler_enemy_sources)?;

        // routes
        let mut routes = Vec::new();
        for r in raw["routes"].as_array().into_iter().flatten() {
            if r.is_null() {
                routes.push(None);
                continue;
            }
            routes.push(Some(Route {
                motion_mode: r["motionMode"].as_i64().unwrap_or(0),
                start: cell(&r["startPosition"]),
                end: cell(&r["endPosition"]),
                checkpoints: r["checkpoints"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|c| Checkpoint { ty: c["type"].as_i64().unwrap_or(0), cell: cell(&c["position"]), time: fp(&c["time"]), reach_offset: (fp(&c["reachOffset"]["x"]), fp(&c["reachOffset"]["y"])), reach_distance: fp(&c["reachDistance"]) })
                    .collect(),
                allow_diagonal: r["allowDiagonalMove"].as_bool().unwrap_or(false),
                visit_every_tile_center: r["visitEveryTileCenter"].as_bool().unwrap_or(false),
                visit_every_node_center: r["visitEveryNodeCenter"].as_bool().unwrap_or(false),
                visit_every_check_point: r["visitEveryCheckPoint"].as_bool().unwrap_or(false),
                spawn_offset: (fp(&r["spawnOffset"]["x"]), fp(&r["spawnOffset"]["y"])),
                spawn_random_range: (fp(&r["spawnRandomRange"]["x"]), fp(&r["spawnRandomRange"]["y"])),
            }));
        }

        // waves
        let mut waves = Vec::new();
        for w in raw["waves"].as_array().into_iter().flatten() {
            let mut fragments = Vec::new();
            for f in w["fragments"].as_array().into_iter().flatten() {
                let mut actions = Vec::new();
                for a in f["actions"].as_array().into_iter().flatten() {
                    let key = a["key"].as_str().unwrap_or("").to_string();
                    let ty = a["actionType"].as_i64().unwrap_or(-1);
                    let enemy = if ty == 0 { crate::scheduler_enemy_data::lookup(&summon_index,&key) } else { None };
                    if ty == 0 && !key.is_empty() && enemy.is_none() {
                        return Err(format!("SPAWN key {key} not in enemyDbRefs"));
                    }
                    actions.push(Action {
                        not_count_in_total: a["notCountInTotal"].as_bool().unwrap_or(false),
                        ty,
                        key,
                        enemy,
                        count: a["count"].as_i64().unwrap_or(0),
                        pre_delay: fp(&a["preDelay"]),
                        interval: fp(&a["interval"]),
                        route: a["routeIndex"].as_u64().unwrap_or(0) as usize,
                        group: opt_str(&a["randomSpawnGroupKey"]),
                        pack: opt_str(&a["randomSpawnGroupPackKey"]),
                        weight: a["weight"].as_i64().unwrap_or(0),
                        hidden: opt_str(&a["hiddenGroup"]),
                        block_fragment: a["blockFragment"].as_bool().unwrap_or(false),
                        auto_preview: a["autoPreviewRoute"].as_bool().unwrap_or(false),
                        auto_display: a["autoDisplayEnemyInfo"].as_bool().unwrap_or(false),
                        managed_by_scheduler: a["managedByScheduler"].as_bool().unwrap_or(true),
                        dont_block_wave: a["dontBlockWave"].as_bool().unwrap_or(false),
                        unharmful_and_always_count_as_killed: a["isUnharmfulAndAlwaysCountAsKilled"].as_bool().unwrap_or(false),
                        force_block_wave_in_branch: a["forceBlockWaveInBranch"].as_bool().unwrap_or(false),
                    });
                }
                fragments.push(Fragment { pre_delay: fp(&f["preDelay"]), actions });
            }
            let max_wait = if w["maxTimeWaitingForNextWave"].is_number() { fp(&w["maxTimeWaitingForNextWave"]) } else { Fp::from_int(-1) };
            waves.push(Wave { pre_delay: fp(&w["preDelay"]), post_delay: fp(&w["postDelay"]), max_wait, fragments });
        }

        // Preserve the level's own rows, then append the initialized Rune
        // output. Unknown producer inputs propagate as RuneOther.
        let mut global_buffs: Vec<Value> = raw["globalBuffs"].as_array().cloned().unwrap_or_default();
        let mut global_runes=Vec::new();
        // RuneManager's equal-priority callbacks traverse reverse input order.
        // Consume the shared registered-source view, including factory nulls.
        for rune in rune_sources.iter().rev() {
            if rune["difficultyMask"].as_i64().unwrap_or(0) & dbit == 0
                || rune["key"].as_str() != Some("env_gbuff_new")
            {
                continue;
            }
            if let Err(why) = append_env_global_buff_new(rune,raw.get("mapData"),&mut global_buffs,&mut global_runes) {
                load_refusals.push((Mech::RuneOther, why));
            }
        }

        let blocked_edges = raw["mapData"]["blockEdges"].as_array().into_iter().flatten().map(|e| BlockedEdge {
            cell: cell(&e["pos"]), direction: e["direction"].as_i64().unwrap_or(0) as i32, motion_mask: e["blockMask"].as_i64().unwrap_or(0),
        }).collect();
        Ok(Level { global_runes, token_card_data: raw["predefines"]["tokenCards"].as_array().cloned().unwrap_or_default(), rune_map_data: raw.get("mapData").cloned(), global_env_runes: rune_sources.iter().filter(|r|r["difficultyMask"].as_i64().unwrap_or(0)&dbit!=0 && r["key"].as_str()==Some("env_system_new")).cloned().collect(), global_buffs, level_runes: rune_sources.iter().filter(|r|r["difficultyMask"].as_i64().unwrap_or(0)&dbit!=0&&matches!(r["key"].as_str(),Some("cbuff_max_cost"|"level_hidden_group_enable"|"level_hidden_group_disable"|"level_predefine_tokens_random_spawn_on_tile"))).cloned().collect(), character_runes: rune_sources.iter().filter(|r| r["difficultyMask"].as_i64().unwrap_or(0) & dbit != 0 && r["key"].as_str().is_some_and(|k| k.starts_with("char_"))).cloned().collect(), branches: raw["branches"].clone(), extra_routes: raw["extraRoutes"].clone(), opera_config: raw["operaConfig"].as_str().map(str::to_owned), level_id, map_random_seed: raw["randomSeed"].as_i64().and_then(|v| i32::try_from(v).ok()), width, height, tiles, blocked_edges, routes, waves, options, enemies, load_refusals, predefined: predefined_insts, enemy_replace, summon_index })
    }
}

/// Talents (C2-C4 shape arms), then the C5 component pass over the prefab
/// objects the arms did not handle, then skills. A talentBlackboard key
/// read by a component object is no longer refused as `EnemyTalent`; a
/// refused object is refused as `Component` instead.
pub fn compile_enemy(t: &mut EnemyTemplate) {
    crate::systems::talent::compile(t);
    let done = t.talent_done.clone();
    let _ = crate::nodes::take_summon_keys();
    let plan = crate::component::compile(t, &|f: &str| done.iter().any(|d| d == f));
    t.summon_keys = crate::nodes::take_summon_keys();
    t.summon_keys.sort();
    t.summon_keys.dedup();
    t.talent_refused.retain(|k| {
        let fam = k.split_once('.').map(|x| x.0).unwrap_or(k).to_ascii_lowercase();
        // `attack@` keys belong to a mode's attack blackboard: kept unless
        // a mode object read them (component.rs `mode_fams`).
        if k.contains("attack@") {
            !plan.consumed_keys.contains(k)
        } else {
            !plan.owned_families.contains(&fam) && !plan.consumed_keys.contains(k)
        }
    });
    if !plan.attack_elements.is_empty() {
        // [STUB AbstractAnimatedAbility.NewElementDamageNode] The per-object
        // ordinary packet owns this payload; never run the old unit-wide copy.
        t.talents.retain(|i| !matches!(i, crate::systems::talent::TalentImpl::ElementOnAttack { .. }));
    }
    t.comp = plan;
    crate::enemy_runes::bind_dynamic(t);
    compile_skills(t);
    t.summon_keys.extend(crate::nodes::take_summon_keys());
    t.summon_keys.sort();t.summon_keys.dedup();
}

/// C4: classify every `skills` entry (`enemy_skill.rs`).
fn compile_skills(t: &mut EnemyTemplate) {
    {
        crate::enemy_skill_objects::compile(t);
        return;
    }

}

/// C12-E (P1 report §2): the DB level records `EnemyDatabase.GetComputedEnemyData`
///  applies, in list order -- every record with level <= N (each
/// through `ApplyDefinedData`, accumulated, not only level N);
/// level < 0: the first record only.
fn db_steps(levels: &[Value], lvl: i64) -> Vec<&Value> {
    if lvl < 0 {
        return levels.first().map(|v| &v["enemyData"]).into_iter().collect();
    }
    levels.iter().filter(|v| v["level"].as_i64().unwrap_or(0) <= lvl).map(|v| &v["enemyData"]).collect()
}

fn pick<'a>(levels: &'a [Value], lvl: i64, overwrite: &'a Value, path: &[&str]) -> Option<&'a Value> {
    // `EnemyDB.TryGet`: the computed DB data, then overwrittenData
    // through ApplyDefinedData -- the last m_defined value wins (C12-E: the
    // DB levels <= N in order, `db_steps`); none defined: the level-0 value.
    let get = |v: &'a Value| -> Option<&'a Value> {
        let mut cur = v;
        for p in path {
            cur = cur.get(*p)?;
        }
        Some(cur)
    };
    if let Some(o) = get(overwrite) {
        if o["m_defined"].as_bool() == Some(true) {
            return Some(&o["m_value"]);
        }
    }
    for d in db_steps(levels, lvl).into_iter().rev() {
        if let Some(x) = get(d) {
            if x["m_defined"].as_bool() == Some(true) {
                return Some(&x["m_value"]);
            }
        }
    }
    let base = levels.iter().find(|v| v["level"].as_i64() == Some(0)).map(|v| &v["enemyData"]);
    base.and_then(|b| get(b)).map(|x| &x["m_value"])
}

/// `AttributesData..ctor` (AttributesData, fields per the
/// rule-spec layout replay): the values a fresh `LevelData.EnemyData.attributes`
/// (+0x28) carries before `EnemyDatabase.GetComputedEnemyData`
/// applies the DB levels through `ApplyDefinedData` ->
/// `_ConvertEnemyAttributes` (the converter's own body is not in the
/// image; it is the Undefinable sibling of `_ApplyUndefinableData`, so only
/// m_defined fields overwrite -- the same rule `pick` already applies to the
/// overwrite and DB levels). Undefined fields therefore keep these ctor values,
/// not the serialized `m_value` placeholder (which is 0 for e.g. 102 of the
/// 172 enemies whose level-0 attackSpeed is undefined).
/// ctor stores: maxHp +0x10 = 100, magicResistance +0x4c = 0.0, cost +0x64 = 1,
/// blockCnt +0x78 = 1, moveSpeed +0x8c = 1.0, attackSpeed +0xa4 = 100.0,
/// baseAttackTime +0xbc = 1.0, respawnTime +0xd4 = 60, hpRecoveryPerSec +0xe8 =
/// 0.0, spRecoveryPerSec +0x100 = 1.0, maxDeployCount +0x118 = 1, tauntLevel
/// +0x140 = 0, massLevel +0x154 = 0; atk +0x24 / def +0x38 are not stored by the
/// ctor (zero-initialised ObscuredInt -> 0).
pub(crate) fn enemy_attribute_ctor_default(name: &str) -> f64 {
    match name {
        "maxHp" => 100.0,
        "cost" | "blockCnt" | "maxDeployCount" => 1.0,
        "moveSpeed" | "baseAttackTime" | "spRecoveryPerSec" => 1.0,
        "attackSpeed" => 100.0,
        "respawnTime" => 60.0,
        _ => 0.0,
    }
}

/// `pick` for an `attributes.<name>` field: the last m_defined value of the
/// overwrite / DB levels <= N, else the `AttributesData..ctor`
/// default (`enemy_attribute_ctor_default`) -- never the undefined level-0
/// `m_value`.
pub(crate) fn pick_enemy_attribute(levels: &[Value], lvl: i64, overwrite: &Value, name: &str) -> f64 {
    let defined = |v: Option<&Value>| -> Option<f64> {
        let x = v?.get("attributes")?.get(name)?;
        (x["m_defined"].as_bool() == Some(true)).then(|| x["m_value"].as_f64().or_else(|| x["m_value"].as_bool().map(|b| b as i64 as f64)).unwrap_or(0.0))
    };
    if let Some(v) = defined(Some(overwrite)) {
        return v;
    }
    for d in db_steps(levels, lvl).into_iter().rev() {
        if let Some(v) = defined(Some(d)) {
            return v;
        }
    }
    enemy_attribute_ctor_default(name)
}

/// Literal Boolean AttributesData fields inherit just like numeric fields;
/// malformed defined input must not silently become a missing immunity.
fn pick_enemy_bool_attribute(levels: &[Value], lvl: i64, overwrite: &Value, name: &str) -> Result<bool, String> {
    for data in std::iter::once(overwrite).chain(db_steps(levels,lvl).into_iter().rev()) {
        let field=&data["attributes"][name];
        if field["m_defined"] != true { continue; }
        return field["m_value"].as_bool().or_else(|| match field["m_value"].as_i64() {
            Some(0)=>Some(false), Some(1)=>Some(true), _=>None,
        }).ok_or_else(||format!("enemy attributes.{name}: defined Boolean value missing/malformed"));
    }
    Ok(false) // AttributesData ctor's explicit zero Boolean default.
}

/// C12-E (P1 report §2): `EnemyDatabase._ApplyBlackboardData` --
/// for each pair of `delta` in order, remove every pair of the same key
/// (`<_ApplyBlackboardData>b__0`: String.op_Equality, ordinal,
/// case-sensitive) and append a copy; keys the delta does not name stay;
/// an empty / null delta changes nothing.
pub(crate) fn apply_talent_bb(out: &mut Vec<(String, f64, Option<String>)>, delta: Option<&Value>) {
    for p in delta.and_then(|d| d.as_array()).into_iter().flatten() {
        let Some(k) = p["key"].as_str() else { continue };
        out.retain(|x| x.0 != k);
        out.push((k.to_string(), p["value"].as_f64().unwrap_or(0.0), p["valueStr"].as_str().map(str::to_string)));
    }
}

/// [STUB EnemyDatabase._ApplySkillData] ApplyDefinedData copies the
/// accumulated ESkillData list before applying its delta. The readable caller
/// and stage data require unmentioned skills to survive: e.g. changing the
/// first "存续先兆" must retain later modes' own duration/columns/interval.
/// Assumption: an explicit delta row replaces the same prefabKey in place;
/// its whole blackboard is authored, rather than borrowing another skill's.
fn apply_enemy_skills(out: &mut Vec<Value>, delta: Option<&Value>) {
    for row in delta.and_then(Value::as_array).into_iter().flatten() {
        if let Some(index) = row["prefabKey"].as_str().and_then(|key| {
            out.iter().position(|old| old["prefabKey"].as_str() == Some(key))
        }) {
            out[index] = row.clone();
        } else {
            out.push(row.clone());
        }
    }
}

fn enemy_template(
    data: &GameData,
    id: &str,
    lvl: i64,
    overwrite: &Value,
    attr_mul: &[HashMap<String, Fp>],
) -> Result<EnemyTemplate, String> {
    let levels = data.enemy_db.get(id).ok_or_else(|| format!("enemy {id} not in enemy_database"))?;
    enemy_template_from(levels, id, lvl, overwrite, attr_mul, &data.custom_profiles)
}

fn enemy_template_from(
    levels: &Value,
    id: &str,
    lvl: i64,
    overwrite: &Value,
    attr_mul: &[HashMap<String, Fp>],
    custom_profiles: &crate::custom_profiles::CustomProfiles,
) -> Result<EnemyTemplate, String> {
    let levels = levels.as_array().ok_or_else(|| format!("enemy {id}: levels not a list"))?;
    // `AttributesData..ctor` defaults for undefined fields
    // (`pick_enemy_attribute`; EN-sgbow-1: undefined attackSpeed is 100, not 0).
    let attr = |name: &str| -> Fp { Fp::from_data(pick_enemy_attribute(levels, lvl, overwrite, name)) };
    let int = |path: &[&str]| -> i64 { pick(levels, lvl, overwrite, path).and_then(|v| v.as_i64()).unwrap_or(0) };
    // One enemy_attribute_mul rune after another, each a field writeback
    // (attributes_data::rune_change: ObscuredInt fields round to even).
    let mul = |k: &str, field: &str, v: Fp| -> Fp {
        attr_mul.iter().fold(v, |v, rune| rune.get(k).map_or(v, |m| crate::attributes_data::rune_change(field, v, *m, true)))
    };
    let mut skills_raw = Vec::new();
    for d in db_steps(levels, lvl) {
        apply_enemy_skills(&mut skills_raw, d.get("skills"));
    }
    apply_enemy_skills(&mut skills_raw, overwrite.get("skills"));
    // C12-E (P1 report §2): talentBlackboard is upserted by key -- the DB
    // levels <= N in order, then overwrittenData (ApplyDefinedData ->
    // _ApplyBlackboardData); C1-C11 took the first non-empty list whole.
    let mut talent_bb = Vec::new();
    for d in db_steps(levels, lvl) {
        apply_talent_bb(&mut talent_bb, d.get("talentBlackboard"));
    }
    apply_talent_bb(&mut talent_bb, overwrite.get("talentBlackboard"));
    let block_cnt = pick_enemy_attribute(levels, lvl, overwrite, "blockCnt") as i64;
    let prefab = pick(levels, lvl, overwrite, &["prefabKey"]).and_then(|v| v.as_str()).filter(|k| !k.is_empty() && (crate::prefab::get().enemy(k).is_some() || custom_profiles.enemy(k).is_some())).unwrap_or(id).to_string();
    let custom_enemy = custom_profiles.enemy(&prefab);
    // Review round 1 (3b b-2 / 5-1 / 4-4 / b-1): Enemy.get_blockVolume
    //  is the prefab `_blockVolume`, not the blockCnt attribute.
    let block_volume = custom_enemy.map(|e| e.block_volume).or_else(|| crate::enemy_side::native_block_volume(&prefab));
    Ok(EnemyTemplate {
        root_geometry: custom_enemy.map(|e| Ok(e.geometry())).unwrap_or_else(|| crate::enemy_root_geometry::resolve(&prefab)),
        rune_dynamic_abilities: Vec::new(),
        mass_level: pick_enemy_attribute(levels,lvl,overwrite,"massLevel") as i64,
        combat_disarm_immune: pick_enemy_bool_attribute(levels, lvl, overwrite, "disarmedCombatImmune")?,
        not_count_in_total: pick(levels, lvl, overwrite, &["notCountInTotal"]).and_then(Value::as_bool).unwrap_or(false),
        key: id.to_string(),
        filter_tags: pick(levels, lvl, overwrite, &["enemyTags"]).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect(),
        prefab: prefab.clone(),
        name: pick(levels, lvl, overwrite, &["name"]).and_then(|v| v.as_str()).unwrap_or(id).to_string(),
        max_hp: mul("max_hp", "maxHp", attr("maxHp")),
        atk: mul("atk", "atk", attr("atk")),
        def: mul("def", "def", attr("def")),
        res: mul("magic_resistance", "magicResistance", attr("magicResistance")),
        move_speed: mul("move_speed", "moveSpeed", attr("moveSpeed")),
        attack_speed: mul("attack_speed", "attackSpeed", attr("attackSpeed")),
        base_attack_time: attr("baseAttackTime"),
        block_cost: block_volume.unwrap_or(block_cnt.max(1)),
        block_cnt,
        block_volume_known: block_volume.is_some(),
        apply_way: int(&["applyWay"]),
        motion: int(&["motion"]),
        range_radius: pick(levels, lvl, overwrite, &["rangeRadius"]).map(fp).unwrap_or(Fp::ZERO),
        native_ability_range_radius: pick(levels, lvl, overwrite, &["rangeRadius"]).and_then(Value::as_f64).map(|n| n as f32),
        life_point_reduce: int(&["lifePointReduce"]),
        taunt_level: attr("tauntLevel"),
        hp_recovery: attr("hpRecoveryPerSec"),
        one_minus_status_resistance: Fp::ONE,
        talent_bb,
        abilities: Vec::new(),
        talents: Vec::new(),
        talent_refused: Vec::new(),
        talent_done: Vec::new(),
        summon_keys: Vec::new(),
        comp: Default::default(),
        unblockable: false,
        skill_count: skills_raw.len(),
        skills_raw,
        skills: Vec::new(),
        skill_refused: Vec::new(),
        skill_objects: Vec::new(),
        // spData is a plain nullable object (no m_defined wrapper): the
        // overwrittenData one, else the last DB level <= N that has one
        // 假设：, else none.
        sp_data: std::iter::once(overwrite.get("spData")).chain(db_steps(levels, lvl).into_iter().rev().map(|d| d.get("spData"))).flatten().find(|v| v.is_object()).map(|v| EnemySpData {
            sp_type: v["spType"].as_i64().unwrap_or(0),
            max_sp: v["maxSp"].as_i64().unwrap_or(0),
            init_sp: v["initSp"].as_i64().unwrap_or(0),
            increment: fp(&v["increment"]),
        }),
        level_type: pick(levels, lvl, overwrite, &["levelType"])
            .and_then(|v| v.as_i64().or_else(|| v.as_str().map(|s| match s { "ELITE" => 1, "BOSS" => 2, _ => 0 })))
            .unwrap_or(0),
        attack_dtype: custom_enemy.map(|e| e.damage_type()).unwrap_or_else(|| {
            match crate::prefab::get().enemy(&prefab).and_then(|p| p.attack.as_ref()).map(|a| a.damage_type) {
                Some(2) => DamageType::Magical,
                Some(3) => DamageType::True,
                _ => DamageType::Physical,
            }
        }),
    })
}

// -------------------------------------------------------------- operators ---



#[derive(Clone, Debug)]
pub struct OperatorTemplate {
    pub level_token_card: Option<crate::level_token_cards::Plan>,
    /// Uninstalled noninitial prefab modes fail before mode publication.
    pub unhosted_modes: std::collections::BTreeMap<u8,Vec<String>>,
    /// Shared plans: per-tick host passes hand out cheap handles, not copies.
    pub equipment_talent_hosts:Vec<std::sync::Arc<crate::equipment_talent_hosts::Plan>>,
    pub equipment_token_hosts:Vec<crate::equipment_token_hosts::Effect>,
    pub equipment_attack_hosts:Vec<crate::equipment_attack_hosts::Plan>,
    pub equipment_controlled_marks:Vec<crate::equipment_attack_hosts::ControlledMark>,
    pub equipment_mode_plans:Vec<crate::equipment_mode_hosts::Plan>,
    pub equipment_trait_hosts:Vec<crate::equipment_trait_hosts::Effect>,
    pub equipment_family_hosts:Vec<crate::equipment_family_hosts::Plan>,
    pub equipment_charge_plan:Option<crate::equipment_charge_hosts::Plan>,
    pub equipment_tokens: std::collections::BTreeMap<String,crate::equipment_data::TokenPlan>,
    pub equipment_effects: Vec<crate::equipment_runtime::Effect>,
    pub trait_combat: Option<crate::trait_combat::Plan>,
    pub summon_trait: Option<crate::trait_summon::Plan>,
    /// [STUB ActiveBuffAbility] Deployment talent explicitly makes the owner airborne.
    pub airborne_on_deploy: bool,
    /// Native Character._GetDefaultModeIndex; None means producer refused.
    pub default_mode_index: Option<u8>,
    /// C34: the default mode's BlockedAndAdvancedSelectorWithRestPostSort
    /// prior abnormal flag (selector_rest_post_sort.rs); None otherwise.
    pub default_prior_abnormal: Option<u32>,
    /// Reset: only certify zero from absent actual input keys;
    /// explicit operator range producers require their mode board Host.
    pub group_range_input_known_absent: bool,
    pub support_trait: Option<crate::trait_support::Plan>,
    pub char_id: String,
    pub name: String,
    pub melee: bool,
    pub profession: String,
    pub relic_extra_professions: std::collections::BTreeSet<String>,
    pub max_hp: Fp,
    pub atk: Fp,
    pub def: Fp,
    pub res: Fp,
    pub cost: i64,
    pub block_cnt: i64,
    pub base_attack_time: Fp,
    pub attack_speed: Fp,
    /// Range grid facing RIGHT: (row offset, col offset).
    pub range: Vec<(i32, i32)>,
    /// C6 AutoLoadBoxRange: the active skill's level `rangeId` grid.
    pub skill_range: Option<Vec<(i32, i32)>>,
    pub damage_type: DamageType,
    /// FLY_FIRST secondary filter (fastshot: 优先攻击空中单位).
    pub fly_first: bool,
    pub skill: Option<crate::skill::SkillDef>,
    /// Refusals that apply to this operator (talent unlocked, medic,...).
    pub refusals: Vec<(Mech, String)>,
    pub sub_profession: String,
    /// Character.data.evolvePhase (the squad entry's; FilterCharacterEvolvePhase).
    pub evolve_phase: usize,
    /// `spRecoveryPerSec` data value (raw of `Attr::SpRecoveryPerSec`).
    pub sp_recovery: Fp,
    /// C3 `InitialCost` talents (sum).
    pub initial_cost_bonus: i64,
    /// Review round 1 (F5): the own-card cost delta of DeckTalentToAddCardCost
    /// talents (sum; opcomp::deck_card_cost, Deck.Card.get_cost ).
    pub card_cost_delta: i64,
    /// C3 `BornSp` talents (sum).
    pub talent_born_sp: Fp,
    /// Trait cost on kill (charger).
    pub cost_on_kill: i64,
    /// C4 conditional talent parts (key, part), `cond.rs`.
    pub cond_parts: Vec<(String, crate::cond::CondPart)>,
    /// C10-O: the Default mode attack hits every blocked enemy (opprefab.rs).
    pub all_blocked: bool,
    /// C10-O lord split (opprefab `combat_split`): (`_attack` atk scale,
    /// `_attack` damage type, `_combat` damage type).
    pub combat_split: Option<(Fp, DamageType, DamageType)>,
    /// The selected skill's mode drops `UpdateAtkScaleByTraitData` (its
    /// `_attack` has none): atk scale 1 while that skill runs.
    pub split_skill_unscaled: bool,
    /// C10-O: the skill mode's attack changes while a duration skill runs.
    pub skill_mode: crate::skill::ModeCtx,
    /// Rarity in stars (1..6).
    pub stars: i64,
    /// C11-O talents run from the operator prefab (opcomp.rs) through the
    /// component interpreter (systems/components.rs), and their text
    /// assertion differences.
    pub comp_talents: Vec<crate::component::CAbility>,
    pub passive_talents: crate::plan_table::Table<crate::talent_passive_buff::Plan>,
    pub small_a_talents: crate::plan_table::Table<crate::talent_small_a::Plan>,
    pub small_b_talents: crate::plan_table::Table<crate::talent_small_b::Plan>,
    pub misc_talents: Vec<crate::talent_misc::Plan>,
    pub small_c_talents: crate::plan_table::Table<crate::talent_small_c::Plan>,
    pub aura_talents: Vec<crate::talent_aura::Plan>,
    pub global_talents: Vec<crate::talent_global_aura::Plan>,
    pub talent_text_diffs: Vec<String>,
    /// Talent indices (0-based) the prefab objects own.
    pub comp_talent_idx: Vec<usize>,
    /// Selected source rows retain original slots; runtime plan indices are
    /// independently compacted and cannot identify a text item.
    pub(crate) talent_effect_items: std::collections::BTreeMap<usize, (Value, String)>,
    pub(crate) equipment_talent_origins: std::collections::BTreeMap<usize, usize>,
    pub(crate) predefined_attacks: Vec<std::sync::Arc<crate::predefined_combat::Plan>>,
    /// A6 g9g: predefined Unit._commonAbilities RangedAttackWithExtraActions
    /// (predefined_ranged_extra.rs), found by Ability.get_searchName.
    pub(crate) predefined_ranged_extra: Vec<std::sync::Arc<crate::predefined_ranged_extra::Plan>>,
    /// C12-O: the `_modes` index and name the selected skill's prefab
    /// buffs switch into (opskill.rs); the operator then carries a mode
    /// state (`systems/components.rs`).
    pub skill_switch: Option<(u8, String)>,
    /// C12-O: skill text assertion differences (the prefab runs regardless).
    pub skill_text_diffs: Vec<String>,
    /// K1: base attributes are the snapshot's `battleAttributes` (native
    /// BattleCharacterData, roguelike char-attribute rows already folded).
    pub battle_attrs: bool,
    /// C14: a predefined token's template (`predefined.rs`), never deployed
    /// by the squad script.
    pub predefined: bool,
    /// C15 (`2`): `UnitMode.get_hasCombat`
    /// (`_combat` != null) of the Default mode and of the selected skill's
    /// switch-into mode (opprefab `combat_class` non-empty).
    pub has_combat: (bool, bool),
    /// K3: `respawnTime` (character_table key frames; the native reads the
    /// attribute snapshot's ObscuredInt seconds).
    pub respawn_time: i64,
    /// K4 (`2`): the BattleCharacterData `respawnTime`
    /// when the snapshot carries it (`Deck.Card.ResetRespawnTime`
    /// reads the card's attribute snapshot: potentials included).
    pub respawn_time_data: Option<i64>,
    /// K3: prefab `_withdrawCostRecoverRatio` / `_maxWithdrawCostRatioOfRawCost`
    /// (data/operator_withdraw.json, `Character.Withdraw` ).
    pub withdraw_ratio: (f32, f32),
    /// Review round 3: the normal attack projectile's hit plan
    /// (projectile_hits.rs `operator`; None: none or refused).
    pub attack_hits: Option<std::sync::Arc<crate::projectile_hits::HitPlan>>,
    /// Review round 4: the Default mode MeleeAttack's input-point area
    /// (area_melee.rs `default_attack`; None: none or refused).
    pub area_melee: Option<std::sync::Arc<crate::area_melee::AreaMelee>>,
    /// Review round 3b: the normal-attack selector's `_targetMotion` of the
    /// Default mode and of the selected skill's switch-into mode
    /// (opprefab.rs `attack_motion`; None: not filtered 假设：).
    pub attack_motion: (Option<i64>, Option<i64>),
}

/// K3: the operator's withdraw refund ratios (prefab fields; 0.5 / 1.0 for
/// the 450 operators the table leaves out).
pub fn operator_withdraw_ratio(char_id: &str) -> (f32, f32) {
    use std::sync::OnceLock;
    static D: OnceLock<std::collections::HashMap<String, (f32, f32)>> = OnceLock::new();
    let m = D.get_or_init(|| {
        let v: Value = serde_json::from_str(crate::rule_data_str!("operator_withdraw.json")).expect("data/operator_withdraw.json");
        v["rows"].as_object().map(|o| o.iter().map(|(k, r)| (k.clone(), (r["withdraw_cost_recover_ratio"].as_f64().unwrap_or(0.5) as f32, r["max_withdraw_cost_ratio_of_raw_cost"].as_f64().unwrap_or(1.0) as f32))).collect()).unwrap_or_default()
    });
    m.get(char_id).copied().unwrap_or((0.5, 1.0))
}

impl GameData {
    /// [STUB BattleDataConverter] A traceable, independently checkable base
    /// for imported attributes. This never replaces the imported values and
    /// never constructs another operator or attaches a compensating Buff.
    pub(crate) fn evidence_base_attributes(&self, sc: &SquadChar) -> Result<std::collections::BTreeMap<String,Value>,String> {
        let c=self.character_table.get(&sc.char_id).ok_or("import base character missing")?;
        let frames=c["phases"].get(sc.evolve_phase).and_then(|p|p["attributesKeyFrames"].as_array())
            .filter(|f|!f.is_empty()).ok_or("import base level frames missing")?;
        let progression=if sc.potential_rank!=0||sc.favor_point!=0||sc.current_equip.is_some() {
            self.equipment_tables.get_or_init(||crate::equipment_data::Tables::load(self))
                .as_ref().map_err(Clone::clone)?.evidence_progression(c,sc)?
        }else{crate::progression::Plan::default()};
        // Level frames alone, then the whole TryGetFinalData composition.
        let table=crate::attributes_data::key_frames(frames,sc.level).ok_or("import base level frames missing")?;
        let progressed=progression.attributes(c,sc.evolve_phase,sc.level)?;
        let mut out=std::collections::BTreeMap::new();
        for (key,field) in [("max_hp","maxHp"),("atk","atk"),("def","def"),("magic_resistance","magicResistance"),
            ("cost","cost"),("block_cnt","blockCnt"),("attack_speed","attackSpeed"),
            ("base_attack_time","baseAttackTime"),("sp_recovery_per_sec","spRecoveryPerSec")] {
            if frames.iter().any(|f|f["data"][field].as_f64().is_none_or(|v|!v.is_finite())) {continue;}
            out.insert(key.into(),serde_json::json!({"character":sc.char_id,"phase":sc.evolve_phase,"level":sc.level,
                "table_field":field,"table_raw":table.fp(field).raw(),"progression":progression.evidence_terms(field),
                "potential_rank":sc.potential_rank,"favor_point":sc.favor_point,"equipment":sc.current_equip,
                "progressed_raw":progressed.fp(field).raw()}));
        }
        Ok(out)
    }

    /// The card's `favorBattlePhase` (favor_table frame of its favorPoint).
    pub(crate) fn favor_battle_phase(&self, sc: &SquadChar) -> Result<i64, String> {
        if sc.favor_point == 0 {
            return Ok(0);
        }
        let tables = self.equipment_tables.get_or_init(|| crate::equipment_data::Tables::load(self)).as_ref().map_err(Clone::clone)?;
        tables.favor_battle_phase(sc.favor_point)
    }

    pub fn operator(&self, sc: &SquadChar) -> Result<OperatorTemplate, String> {
        self.operator_with_character_runes(sc,&[])
    }
    /// [STUB CharacterData.UniqueEquipPair] The INITIAL badge (uniequip_table
    /// type INITIAL, "ORIGINAL"; no battle_equip_table entry) is the unmodded
    /// state: selecting it selects no module. Recordings carry it as a bare
    /// key without a level. Any other selection keeps the strict path.
    pub(crate) fn module_selection<'a>(&self,sc:&'a SquadChar)->Result<std::borrow::Cow<'a,SquadChar>,String>{
        let Some(raw)=sc.current_equip.as_deref() else {return Ok(std::borrow::Cow::Borrowed(sc));};
        let parsed:Option<Value>=serde_json::from_str(raw).or_else(|_|serde_json::from_str(&raw.replace('\'',"\""))).ok();
        let key=parsed.as_ref().and_then(|v|v["key"].as_str()).unwrap_or(raw);
        let tables=self.equipment_tables.get_or_init(||crate::equipment_data::Tables::load(self)).as_ref().map_err(Clone::clone)?;
        if !tables.is_initial(key,&sc.char_id)? {return Ok(std::borrow::Cow::Borrowed(sc));}
        let mut bare=sc.clone();bare.current_equip=None;Ok(std::borrow::Cow::Owned(bare))
    }
    /// [STUB EquipmentData.tokenAttributeBlackboard] Shared token producers
    /// use the selected module's data before constructing cards or entities.
    pub fn equipment_token(&self,id:&str,sc:&SquadChar)->Result<Value,String>{
        self.equipment_token_in_context(id,sc,None)
    }
    pub fn equipment_token_in_context(&self,id:&str,sc:&SquadChar,game_tag:Option<&str>)->Result<Value,String>{
        self.equipment_token_in_map(id,sc,game_tag,None)
    }
    pub fn equipment_token_in_map(&self,id:&str,sc:&SquadChar,game_tag:Option<&str>,map_data:Option<&Value>)->Result<Value,String>{
        let c=self.character_table.get(id).ok_or_else(||format!("token {id} missing"))?;
        let sc=&*self.module_selection(sc)?;
        if sc.current_equip.is_none(){return Ok(c.clone());}
        self.equipment_tables.get_or_init(||crate::equipment_data::Tables::load(self))
            .as_ref().map_err(Clone::clone)?.token(c,id,sc,game_tag,map_data)
    }
    pub fn equipment_character(&self,sc:&SquadChar,game_tag:Option<&str>)->Result<Value,String>{
        self.equipment_character_in_map(sc,game_tag,None)
    }
    pub fn equipment_character_in_map(&self,sc:&SquadChar,game_tag:Option<&str>,map_data:Option<&Value>)->Result<Value,String>{
        let c=self.character_table.get(&sc.char_id).ok_or("equipment owner missing")?;
        let sc=&*self.module_selection(sc)?;
        if sc.current_equip.is_none(){return Ok(c.clone());}
        self.equipment_tables.get_or_init(||crate::equipment_data::Tables::load(self))
            .as_ref().map_err(Clone::clone)?.character(c,sc,game_tag,map_data)
    }
    pub fn operator_with_character_runes(&self, sc: &SquadChar, runes:&[Value]) -> Result<OperatorTemplate,String> {
        self.operator_with_character_runes_in_map(sc,runes,None)
    }
    pub(crate) fn operator_with_character_runes_in_map(&self,sc:&SquadChar,runes:&[Value],map_data:Option<&Value>)->Result<OperatorTemplate,String>{
        self.operator_with_equipment_context(sc,runes,map_data,None)
    }
    pub fn operator_with_equipment_context(&self,sc:&SquadChar,runes:&[Value],map_data:Option<&Value>,game_tag:Option<&str>)->Result<OperatorTemplate,String>{
        let selection=if self.character_table.get(&sc.char_id).is_some() {self.module_selection(sc)?} else {std::borrow::Cow::Borrowed(sc)};
        let sc=&*selection;
        let base = &self.character_table[&sc.char_id];
        // [STUB ] A-9805: DATA_ONLY equipment candidates feed the
        // same ordinary talent compiler as the base character. Other module
        // parts remain explicitly refused below; attributes are not reapplied.
        let equipment = sc.current_equip.as_ref().map(|_| {
            self.equipment_tables.get_or_init(|| crate::equipment_data::Tables::load(self))
                .as_ref().map_err(Clone::clone).and_then(|t| t.character(base, sc, game_tag,map_data))
        });
        let c = equipment.as_ref().and_then(|r| r.as_ref().ok()).unwrap_or(base);
        if c.is_null() {
            return Err(format!("{} not in character_table", sc.char_id));
        }
        let phase = &c["phases"][sc.evolve_phase];
        if phase.is_null() {
            return Err(format!("{} has no phase {}", sc.char_id, sc.evolve_phase));
        }
        let max_level = phase["maxLevel"].as_i64().unwrap_or(1);
        let kf = phase["attributesKeyFrames"].as_array().ok_or("attributesKeyFrames")?;
        // A-7002: the native level -> attributes rule for an out-of-range level
        // is unread (BattleDataConverter._ConvertInternal and
        // CharacterUtil.TryGetCharData carry no body on rule-spec), so the
        // 1..maxLevel guard stays unless the answer cannot depend on it: when
        // every attributesKeyFrame of the phase carries identical data, clamp,
        // last-frame and extrapolation all produce the same attribute set, so

        // guard for every level.
        let level_independent = kf.first().is_some_and(|f| kf.iter().all(|g| g["data"] == f["data"]));
        let relax = level_independent;
        if sc.level < 1 || (sc.level > max_level && !relax) {
            return Err(format!("{} level {} outside 1..{max_level}", sc.char_id, sc.level));
        }
        let progression=if sc.battle_attributes.is_none()&&(sc.potential_rank!=0||sc.favor_point!=0||sc.current_equip.is_some()) {
            self.equipment_tables.get_or_init(||crate::equipment_data::Tables::load(self)).as_ref().map_err(Clone::clone).and_then(|t|t.progression(c,sc))
        }else{Ok(crate::progression::Plan::default())};
        // AttributesCalculator.TryGetFinalData (attributes_data.rs): stored
        // AttributesData fields, ObscuredInt ones already rounded.
        let fallback=crate::progression::Plan::default();
        let attrs=progression.as_ref().unwrap_or(&fallback).attributes(c,sc.evolve_phase,sc.level)?;
        let a = |n: &str| attrs.fp(n);
        let range_id = phase["rangeId"].as_str().unwrap_or("0-1");
        let grids = |id: &str| -> Vec<(i32, i32)> {
            self.range_table[id]["grids"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|g| (g["row"].as_i64().unwrap_or(0) as i32, g["col"].as_i64().unwrap_or(0) as i32))
                .collect()
        };
        let mut range = grids(range_id);
        let profession = c["profession"].as_str().unwrap_or("").to_string();
        let desc = c["description"].as_str().unwrap_or("");
        let mut refusals = Vec::new();
        if let Err(e)=&progression {refusals.push((Mech::CharPotentialTrustModule,format!("{}: attribute progression refused: {e}",sc.char_id)));}
        if let Some(Err(e)) = &equipment {
            refusals.push((Mech::CharPotentialTrustModule, format!("{}: equipment talent data refused: {e}", sc.char_id)));
        }
        let custom_op = self.custom_profiles.operator(&sc.char_id);
        // C10-O: the operator prefab's attack modes (opprefab.rs).
        let default_mode_index = if custom_op.is_some() {
            Some(0)
        } else {
            match crate::mode_data::operator_default(c, sc, &self.skill_table) {
                Ok(i) => Some(i),
                Err(e) => { refusals.push((Mech::ModeAttack, format!("{}: {e}", sc.char_id))); None }
            }
        };
        let default_mode = default_mode_index.and_then(|i| crate::opcomp::data().modes.get(&sc.char_id)
            .and_then(|ms| ms.get(i as usize)).and_then(|name| crate::opprefab::modes(&sc.char_id).and_then(|ms| ms.get(name))));
        // A changed default attack requires the corresponding attack/selector
        // host too. Never call a state-only mode change complete.
        if default_mode_index.is_some_and(|i| i != 0) && default_mode != crate::opprefab::default_mode(&sc.char_id)
            && !crate::module_runtime_wave53_modes::default_hosted(self,c,sc) && crate::selector_rest_post_sort::prior(&sc.char_id, default_mode_index).is_none() && !default_mode.is_some_and(|m|crate::operator_mode_aura::default_attack_host(c,sc,m)||crate::module_runtime_skill_modes::default_attack(self,c,sc,m)) {
            refusals.push((Mech::ModeAttack, format!("{}: nonzero default attack host differs from Default", sc.char_id)));
        }
        // C12-O: the selected skill compiles first -- its prefab names the
        // mode it switches into (Character._modes index), which decides the
        // skill-mode attack and the talent copies.
        // Review round 5: the selected (rune-preprocessed) level, for the
        // ActiveAbilityWrapper route below.
        let mut selected_level: Option<Value> = None;
        let mut skill = c["skills"][sc.skill_index]["skillId"].as_str().and_then(|sid| {
            let mut level=self.skill_table[sid]["levels"][sc.main_skill_lvl.saturating_sub(1)].clone();
            if level.is_null(){return None;}
            // PC SkillDB.TryGetSkill(MainSkill)2155ba0 passes this field to
            // SkillDataBundle.TryGetSkill2579d60. It takes precedence over
            // the selected table prefabId, including an authored null id.
            if let Some(key)=c["skills"][sc.skill_index]["overridePrefabKey"].as_str().filter(|s|!s.is_empty()){
                level["prefabId"]=Value::String(key.into());
            }
            if !runes.is_empty(){
                let result=crate::character_runes::CharacterMeta::from_table(&sc.char_id,c).and_then(|meta|
                    crate::character_runes::RunePlan::compile_in_map(runes,map_data).preprocess_skill_level(&meta,&mut level));
                if let Err(e)=result {refusals.push((Mech::RuneOther,format!("{} mainSkill: {e}",sc.char_id)));return None;}
            }
            selected_level=Some(level);
            if let Some(custom_sk) = self.custom_profiles.compile_skill(sid, selected_level.as_ref().unwrap()) {
                Some(custom_sk)
            } else {
                crate::skill::compile_level(sid,selected_level.as_ref().unwrap(),Some(&sc.char_id))
            }
        });
        if let Some(skill) = skill.as_mut() { crate::prefab_ability_group::bind(skill, self, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::skill_other_remaining::bind(skill,c,sc); crate::skill_other_modes::bind(skill,self,c,sc); }
        if let Some(skill) = skill.as_mut() { crate::skill_other_dependencies::bind(skill,self,c,sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_around_target::bind(skill, c, sc); crate::prefab_other_ak::bind(skill,self,c,sc); }
        if let Some(skill) = skill.as_mut() { crate::healing_talents::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() {
            crate::ammo::bind(skill, c, sc, &self.character_table);
            crate::replacement_remaining::bind(skill, &self.character_table);
        }
        if let Some(skill) = skill.as_mut() { crate::multi_target::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::area_mode::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_extra::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_attack::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_support::bind(skill, self, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_lp_support::bind(skill, self, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_lp_attack::bind(skill, self, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_lp_core::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_wz::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_lp_special::bind(skill, self, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_talent::bind(skill, self, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_field::bind(skill, self, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_cooperation::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_recovery::bind(skill, self, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_terrain::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_brand::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_hunter::bind(skill, self, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_tv_core::bind(skill, self, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_tv_attack::bind(skill, self, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_active_tv_support::bind(skill, self, c, sc); }
        if let Some(skill) = skill.as_mut() { if let Err(e)=crate::prefab_active_tv_tokens::bind(skill, self, c, sc){skill.refusal=Some(e);} }
        if let Some(skill) = skill.as_mut() { crate::prefab_target_cast::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_other_lz::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_other_lz_tokens::bind(skill,self,c,sc); }
        if let Some(skill) = skill.as_mut() { crate::prefab_other_lz_attacks::bind(skill,self,c,sc); }

        if let Some(skill) = skill.as_mut() { crate::area_funnel::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::crowd_summons::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::crowd_control::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::crowd_special::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::crowd_displacement::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::talent_probability_cost::bind(skill, c, sc); }
        if let Some(skill) = skill.as_mut() { crate::passive::bind(skill, c, sc, &self.character_table);
            if let Err(e)=crate::equipment_wave48_a::bind_device(skill,self,c,sc,game_tag){refusals.push((Mech::CharPotentialTrustModule,e));}
        }
        if let Some(skill)=skill.as_mut(){crate::operator_mode_aura::bind_modes(skill,self,c,sc);}
        let skill_switch = skill.as_ref().and_then(|s| s.prefab.as_ref()).and_then(|p| p.mode.clone());
        let skill_mode = skill_switch.as_ref().and_then(|(_, n)| crate::opprefab::modes(&sc.char_id).and_then(|m| m.get(n)));
        let mut support_trait = crate::trait_support::compile(c, sc.evolve_phase as i64, sc.level, sc.potential_rank)
            .or_else(||crate::equipment_trait_hosts::support(c,sc.evolve_phase as i64,sc.level,sc.potential_rank))
            .or_else(||crate::trait_summon::deployment_base(c).and_then(|base|crate::trait_support::compile(&base,sc.evolve_phase as i64,sc.level,sc.potential_rank)));
        if let Some(p)=support_trait.as_mut().filter(|p|p.kind==crate::trait_support::Kind::Chain){p.jump_grids=self.range_grids("x-4").expect("healing chain projectile range x-4");}
        // Healer (FarHeal): the trait PassiveBuffAbility's `<id>_trait` buff
        // carries blackboard range_id (2-3 for all five). Its template runs
        // on ON_OUTPUT_MODIFIER CheckTargetInRange (CheckTargetInRange.Execute:
        // empty _rangeId -> blackboard range_id, source direction,
        // LitePhysicsUtil.CheckOverlapInBox) -> IfNot -> ModifierScaleUp, so
        // only targets outside that range get heal_scale. jump_grids holds
        // the near-zone grids.
        if let Some(p)=support_trait.as_mut().filter(|p|p.kind==crate::trait_support::Kind::FarHeal){
            let rid=crate::opcomp::traits_data().traits.get(&sc.char_id).into_iter().flatten()
                .flat_map(|c|c.buffs.values().flatten()).flat_map(|b|b.bb.iter())
                .find(|(k,_,_)|k=="range_id").and_then(|(_,_,s)|s.clone());
            p.jump_grids=rid.as_deref().and_then(|r|self.range_grids(r)).unwrap_or_else(||panic!("{}: healer trait range_id",sc.char_id));
        }
        let damage_type = if let Some(co) = custom_op {
            co.damage_type()
        } else if profession == "MEDIC" {
            // C4 `MedicHeal`: the physician trait 恢复友方单位生命 exactly;
            // other medic traits (multi-target, chain, element,...) refuse.
            // The trait prose carries <@ba.kw> markup; compare its rendered
            // text. 「不受部署数量限制」 is the authored Character
            // _occupiedRemainingCharacterCnt=0 (systems/passive.rs
            // passive_uses_slot), 「再部署时间极长」 the data respawnTime.
            let plain = crate::optalent::trait_text(c);
            if support_trait.is_none() && !(c["subProfessionId"].as_str() == Some("physician") && (plain == "恢复友方单位生命" || plain == "恢复友方单位生命，且不受部署数量限制，但再部署时间极长")) {
                refusals.push((Mech::MedicHealOther, format!("{}: {desc}", sc.char_id)));
            }
            // C24 (`1`): the prefab's Default normal attack
            // decides heal vs damage, not the profession. A damage attack
            // class with a damage type (incantation medics: RangedAttack,
            // `_damageType` 2, AdvancedSelector `_targetSide` 2) attacks
            // enemies; Heal / RangedHeal slots carry no damage type. The
            // trait heal of the incantation medic stays refused above.
            match default_mode.filter(|m| m.plain()).and_then(|m| m.dtype()) {
                Some(t) => t,
                _ => DamageType::Heal,
            }
        } else if let Some(t) = default_mode.and_then(|m| m.dtype()) {
            // C10-O: the Default mode attack's `_damageType` (prefab) over
            // the description words (技能开启时普通攻击会造成法术伤害 is a
            // PHYSICAL default attack).
            t
        } else if desc.contains("法术伤害") {
            DamageType::Magical
        } else {
            DamageType::Physical
        };
        let mut trait_combat = crate::trait_combat::compile(c,sc.evolve_phase as i64,sc.level,sc.potential_rank);
        let trait_family = if custom_op.is_some() {
            crate::optalent::TraitFamily::Covered { cost_on_kill: None }
        } else {
            crate::optalent::classify_trait_for(c, Some(&sc.char_id))
        };
        // Review round 3: the normal attack projectile's hit behaviours
        // (projectile_hits.rs) and the area trait texts they carry.
        let op_hits = {
            // [STUB FunnelNormalAttack] The literal floating-unit producer owns its hits.
            // A Default `_attack` of class MeleeAttack fires nothing: only
            // RangedAttack and its subclasses have CreateProjectile (f699c0);
            // `op_projectile` is the first RangedAttack of any mode (lava2's
            // and skfire's are their skill modes').
            let melee_attack = default_mode_index.and_then(|i| crate::character_attack_flow::mode(&sc.char_id, Some(i as usize)).ok())
                .and_then(|m| m.slot("_attack").ok().flatten()).is_some_and(|s| s.class == "MeleeAttack");
            // The literal funnel host replaces the normal attack, so it
            // drops the `_attack` projectile. A CammouTrait owner runs the
            // prefab instead (systems/cammou_funnel.rs): its `_attack` is the
            // RangedAttack char_328_cammou/Modes/Default/Body/Attack, which
            // fires through RangedAttack.OnCastOnTarget f6a9b0 ->
            // CreateProjectile f699c0 (device c10-cammou: create_projectile
            // <RangedAttack> 516, <FunnelNormalAttack> 517); CammouTrait
            // itself (ctor fe05c0, DoSetData fe0150, Reset fe0370,
            // SetFunnelAtkScale fe0410) creates nothing; MultiFunnelTrait
            // (kjera / gdglow / rockr / malist / tmslot) the same
            // (cammou_funnel::owns; whitw2 keeps the literal host).
            let fired = if melee_attack || crate::trait_summon::compile(c,sc.evolve_phase as i64,sc.level,sc.potential_rank).is_some_and(|p|p.kind==crate::trait_summon::Kind::Funnel) && !crate::cammou_funnel::owns(&sc.char_id) || default_mode.and_then(|m|m.dtype())==Some(DamageType::Heal) || c["position"].as_str() == Some("MELEE") && default_mode.is_none_or(|m| !m.combat_split()) { None } else { crate::prefab::get().op_projectile.get(&sc.char_id).map(String::as_str) };
            let talents: Vec<(String, &Value)> = c["talents"].as_array().into_iter().flatten()
                .filter_map(|t| crate::optalent::active_candidate(t, sc.evolve_phase as i64, sc.level, sc.potential_rank as i64))
                .map(|cand| (cand["name"].as_str().unwrap_or("").to_string(), cand)).collect();
            let skill_bb = c["skills"][sc.skill_index]["skillId"].as_str().and_then(|sid| {
                let lv = &self.skill_table[sid]["levels"][sc.main_skill_lvl.saturating_sub(1) as usize]["blackboard"];
                (!lv.is_null()).then(|| (sid.to_string(), lv))
            });
            let text = crate::optalent::trait_text(c);
            crate::projectile_hits::operator(&crate::projectile_hits::OperatorInput {
                char_id: &sc.char_id,
                fired,
                trait_cand: crate::optalent::active_candidate(&c["trait"], sc.evolve_phase as i64, sc.level, sc.potential_rank as i64),
                trait_text: &text,
                magical: damage_type == DamageType::Magical,
                talents,
                skill: skill_bb,
            })
        };
        // Review round 4: a Default MeleeAttack that selects at the input
        // point (area_melee.rs) is the area of a projectile-less trait.
        // area_melee.rs `_scaleble`: the area's collider radius holds only
        // while the options radius is negative, i.e. no blackboard of the
        // operator names "range_scale" / "ability_range_radius".
        // A single-spell MultiMeleeAttack needs no "times" key either.
        let range_keys = [&c["trait"], &c["talents"]].iter().any(|v| { let s = v.to_string(); s.contains("range_scale") || s.contains("ability_range_radius") || s.contains("\"times\"") || s.contains("\"attack@times\"") });
        let area_melee = match crate::area_melee::default_attack(&sc.char_id).and_then(|a| if a.is_some() && range_keys { Err("area radius (range_scale / ability_range_radius) or MultiMeleeAttack times from the blackboard not hosted".into()) } else { Ok(a) }) {
            Ok(a) => a.map(std::sync::Arc::new),
            Err(e) => {
                if trait_combat.is_none() { refusals.push((Mech::SplashOrMultiTarget, format!("{}: area normal attack {e}; the input target alone is hit", sc.char_id))); }
                None
            }
        };
        // A7 blastcasters (P3 c10-ifrit, 20261118-075711): the LineArea
        // trait's area is the Default MeleeAttack's FROM_OWNER
        // AutoLoadBoxRange selector (area_melee.rs `default_owner_area`).
        // Unhosted fields keep the literal host (no refusal: it still runs).
        // The Scatter trait's area is the same FROM_OWNER attack (Executor,
        // P3 03-08 20261119-002714: cast 1593, hit 1616; trait_combat.rs).
        let area_melee = if area_melee.is_none() && trait_combat.as_ref().is_some_and(|p| matches!(p.kind, crate::trait_combat::Kind::LineArea | crate::trait_combat::Kind::Scatter)) {
            crate::area_melee::default_owner_area(&sc.char_id).ok().flatten().map(std::sync::Arc::new)
        } else { area_melee };
        // P3 D6: an area trait whose area the prefab attack carries (a Default
        // MeleeAttack selecting at the input point, or the projectile's hit
        // behaviours) attacks through the prefab cast; the literal host is
        // only the fallback when no prefab carrier exists. PC rule-spec evidence
        // P3 traces 20261116-184618 (Lava: hits 39 frames after the literal
        // host's instant settle).
        if trait_combat.as_ref().is_some_and(|p|matches!(p.kind,crate::trait_combat::Kind::ArtsArea|crate::trait_combat::Kind::PhysicalArea|crate::trait_combat::Kind::LineArea))
            && op_hits.plan.is_ok() && (area_melee.is_some() || matches!(op_hits.plan, Ok(Some(_)))) { trait_combat = None; }
        // [STUB ] Prefer known asset radii/timing over unstated defaults.
        if let Some(p)=trait_combat.as_mut() {
            if let Ok(Some(h))=&op_hits.plan { p.radius=h.radius; if h.stop_delay>Fp::ZERO {p.delay=h.stop_delay;} }
            else if let Some(a)=area_melee.as_ref() { p.radius=a.radius; }
            if let Some(speed)=crate::prefab::get().op_projectile.get(&sc.char_id).and_then(|k|crate::prefab::get().projectiles.get(k)).and_then(|p|p.speed).filter(|v|*v>0.0) { p.projectile_speed=Fp::from_data(speed); }
        }
        let area_text = {
            let t = crate::optalent::trait_text(c);
            (t == crate::projectile_hits::AREA_TRAITS[0] && damage_type == DamageType::Magical)
                || (t == crate::projectile_hits::AREA_TRAITS[1] && damage_type == DamageType::Physical)
                || (t == "攻击造成超远距离的群体法术伤害" && damage_type == DamageType::Magical && area_melee.as_ref().is_some_and(|a| a.own_range))
        };
        let melee_area_trait = area_melee.is_some() && area_text && matches!(op_hits.plan, Ok(None));
        let area_trait = matches!(op_hits.trait_covered, Ok(true)) || melee_area_trait;
        if trait_combat.is_none() { match (&op_hits.plan, &op_hits.trait_covered) {
            (Err(e), _) => refusals.push((Mech::SplashOrMultiTarget, format!("{}: normal attack {e}; the trace target alone is hit", sc.char_id))),
            (Ok(_), Err(_)) if melee_area_trait => {}
            (Ok(_), Err(e)) => refusals.push((Mech::SplashOrMultiTarget, format!("{}: area trait: {e}", sc.char_id))),
            _ => {}
        }
        }
        // Splash / multi-target descriptions (C1 single target only); C10-O:
        // a covered trait (all blocked enemies from the prefab) is not one.
        if (desc.contains("范围") || desc.contains("同时攻击") || desc.contains("多个")) && !area_trait && !matches!(trait_family, crate::optalent::TraitFamily::Covered { .. }) {
            refusals.push((Mech::SplashOrMultiTarget, sc.char_id.clone()));
        }
        // Talents (C3, optalent.rs): the candidate this entry unlocks, by
        // shape + text; anything not executed is refused.
        let mut initial_cost_bonus = 0;
        let mut card_cost_delta = 0;
        let mut talent_born_sp = Fp::ZERO;
        let mut cond_parts = Vec::new();
        let mut comp_talents: Vec<crate::component::CAbility> = Vec::new();
        let mut passive_talents = Vec::new();
        let mut small_a_talents = Vec::new();
        let mut misc_talents = Vec::new();
        let mut small_c_talents = Vec::new();
        let mut small_b_talents = Vec::new();
        let mut aura_talents = Vec::new();
        let mut global_talents = Vec::new();
        let mut equipment_talent_hosts=Vec::new();
        let mut equipment_talent_origins = std::collections::BTreeMap::new();
        if let Some(p)=crate::module_runtime_effects::placement(c){equipment_talent_hosts.push(p);}
        let mut equipment_token_hosts=Vec::new();
        let mut equipment_attack_hosts=Vec::new();
        let mut equipment_controlled_marks=Vec::new();
        let mut equipment_mode_plans=Vec::new();
        let mut equipment_family_hosts=Vec::new();
        let mut equipment_charge_talent=None;
        let mut talent_text_diffs = Vec::new();
        let mut comp_talent_idx = Vec::new();
        match crate::operator_passive_carriers::common(&sc.char_id) {
            Ok(abilities)=>for ability in abilities {if !comp_talents.iter().any(|a|a.path==ability.path){comp_talents.push(ability);}},
            Err(why)=>refusals.push((Mech::OperatorTalent,why)),
        }
        for (ti, t) in c["talents"].as_array().into_iter().flatten().enumerate() {
            if let Some(co) = custom_op {
                if let Some(cand) = crate::optalent::active_candidate(t, sc.evolve_phase as i64, sc.level, sc.potential_rank) {
                    let bb = crate::skill::blackboard(&cand["blackboard"]);
                    co.apply_talents(&sc.char_id, &bb, &mut initial_cost_bonus, &mut talent_born_sp, &mut cond_parts);
                    comp_talent_idx.push(ti);
                }
                continue;
            }
            if let Some(cand)=crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank) {
                if let Some(result)=crate::operator_passive_carriers::priority_talent(cand,&sc.char_id,ti,skill_switch.as_ref().map(|(m,n)|(*m,n.as_str()))) {
                    // Reserve the complete native family before every literal/module route.
                    // A missing Host refuses, rather than retaining a partial old formula.
                    comp_talent_idx.push(ti);
                    match result {
                        Ok(plan)=>{if let Some(id)=plan.range_override {range=grids(&id);} comp_talents.extend(plan.abilities);talent_text_diffs.extend(plan.text_diff);},
                        Err(why)=>refusals.push((Mech::OperatorTalent,format!("{}:{ti}: {why}",sc.char_id))),
                    }
                    continue;
                }
                if let Some(mut p)=crate::module_runtime_wave54_remaining::talent(cand).or_else(||crate::module_runtime_wave54_sandbox::talent(cand).or_else(||crate::module_runtime_wave54_rosmon::talent(cand))).or_else(||crate::module_runtime_wave54_phoenix::talent(cand)).or_else(||crate::module_runtime_wave54_shadow::talent(cand)).or_else(||crate::module_runtime_wave54_irene::talent(cand)).or_else(||crate::module_runtime_wave54_goal::talent(cand)).or_else(||crate::module_runtime_wave54_modes::talent(cand)).or_else(||crate::module_runtime_wave54::talent(cand)).or_else(||crate::module_runtime_wave53_talents::talent(cand)).or_else(||crate::module_runtime_effects::talent(cand)).or_else(||crate::opcomp::talent_objects(cand,&sc.char_id,cand["prefabKey"].as_str().unwrap_or("")).and_then(|o|crate::module_runtime_effects::from_objects(cand,o))).or_else(||crate::equipment_wave48_c::talent(cand)).or_else(||crate::equipment_wave48_b::talent(cand)).or_else(||crate::equipment_wave48_a::talent(cand)).or_else(||crate::equipment_wave47::talent(cand)){
                    match crate::equipment_talent_hosts::bind(&mut p,self,sc){Ok(())=>{if let Some(id)=&p.range_override {range=grids(id);}equipment_talent_origins.insert(equipment_talent_hosts.len(), ti);equipment_talent_hosts.push(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,e))}continue;
                }
                // [STUB EquipmentData] A complete selected literal family is
                // compiled before skill-owned base talent exclusion. These
                // plans keep the ordinary consumers and selected operands.
                if let Some(route)=crate::equipment_wave48_b::route(cand).or_else(||crate::module_runtime_wave53_talents::route(cand,&sc.char_id).filter(|r|matches!(r,crate::opcomp::Route::AuraText(p)if p.kind==crate::talent_aura::Kind::DeathSummon))){
                    let bound=match route {
                        crate::opcomp::Route::SmallAText(mut p)=>crate::talent_small_a::bind(&mut p,c,sc,self).map(|()|small_a_talents.push(p)),
                        crate::opcomp::Route::SmallBText(mut p)=>crate::talent_small_b::bind(&mut p,self,sc).map(|()|small_b_talents.push(p)),
                        crate::opcomp::Route::AttackText(mut p)=>crate::equipment_attack_hosts::bind(&mut p,self).map(|()|{p.source_talent=Some(ti);equipment_attack_hosts.push(p)}),
                        crate::opcomp::Route::AuraText(mut p)=>{p.source=sc.char_id.clone();crate::talent_aura::bind(&mut p,self,sc.skill_index).map(|()|aura_talents.push(p))},
                        _=>Err("module literal route has no ordinary consumer".into()),
                    };
                    match bound {Ok(())=>comp_talent_idx.push(ti),Err(e)=>refusals.push((Mech::OperatorTalent,e))}
                    continue;
                }
                if let Some(result)=crate::equipment_mode_remaining::compile(cand,self,support_trait.as_ref()){
                    match result{Ok(p)=>{equipment_mode_plans.push(crate::equipment_mode_hosts::Plan::Remaining(p));comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,e))}continue;
                }
                if let Some(result)=crate::equipment_charge_hosts::compile(cand){
                    match result{Ok(p)=>{equipment_charge_talent=Some(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,e))}continue;
                }
                // [STUB Down] Preserve the complete selected down/revive
                // body before additional module carriers reserve this slot.
                if cand["description"].as_str().is_some_and(|s|s.contains("倒地并获得")) {
                    match crate::talent_small_c::compile(cand,None) {
                        Some(mut p)=>match crate::talent_small_c::bind(&mut p,self,sc){Ok(())=>{p.source_talent=Some(ti);small_c_talents.push(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,e))},
                        None=>refusals.push((Mech::OperatorTalent,"selected down talent operands absent".into())),
                    }
                    continue;
                }
                if let Some(objects)=crate::opcomp::talent_objects(cand,&sc.char_id,cand["prefabKey"].as_str().unwrap_or("")){
                    if let Some(result)=crate::equipment_wave48_b::hidden_cost(cand,objects,sc.skill_index){
                        match result {
                            Ok(Some(mut p))=>{
                                // [STUB DecklikeRuntimeCostTalent] The ordinary first-card
                                // price consumer serves every verified self-only build-state grant.
                                match crate::equipment_attack_hosts::bind(&mut p,self){Ok(())=>{p.source_talent=Some(ti);equipment_attack_hosts.push(p)},Err(e)=>refusals.push((Mech::OperatorTalent,e))}
                            },
                            Ok(None)=>{},
                            Err(e)=>refusals.push((Mech::OperatorTalent,e)),
                        }
                        comp_talent_idx.push(ti);continue;
                    }
                    if let Some(plan)=crate::equipment_native_stats_remaining::heal_targets(cand,objects){equipment_mode_plans.push(plan);comp_talent_idx.push(ti);continue;}
                    if let Some(result)=crate::equipment_native_helpers::compile(cand,objects){
                        match result{Ok(mut p)=>{crate::equipment_native_helpers::bind(&mut p,self);equipment_talent_origins.insert(equipment_talent_hosts.len(), ti);equipment_talent_hosts.push(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,e))}continue;
                    }
                    if let Some(result)=crate::equipment_family_hosts::compile(cand,objects){
                        match result{Ok(mut p)=>{crate::equipment_family_hosts::bind(&mut p,self);if !equipment_family_hosts.contains(&p){equipment_family_hosts.push(p);}comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,e))}continue;
                    }
                }
                if cand["$equipmentModeCandidate"].is_object() {
                    let raw=&cand["$equipmentModeCandidate"];
                    let prose=cand["$equipmentModeProse"].as_str().unwrap_or("");
                    let key=raw["prefabKey"].as_str().unwrap_or("");
                    let objects=crate::opcomp::talent_objects(raw,&sc.char_id,key);
                    match crate::equipment_mode_hosts::compile(raw,prose,objects,false,game_tag) {
                        Some(Ok(compiled))=>{
                            if compiled.keep_ordinary {
                                match crate::equipment_mode_hosts::ordinary(raw,prose,objects,&compiled.plan) {
                                    Some(Ok(crate::equipment_mode_hosts::Ordinary::SmallA(mut p)))=>match crate::talent_small_a::bind(&mut p,c,sc,self){Ok(())=>small_a_talents.push(p),Err(e)=>refusals.push((Mech::OperatorTalent,e))},
                                    Some(Ok(crate::equipment_mode_hosts::Ordinary::SmallB(mut p)))=>match crate::talent_small_b::bind(&mut p,self,sc){Ok(())=>small_b_talents.push(p),Err(e)=>refusals.push((Mech::OperatorTalent,e))},
                                    Some(Err(e))=>refusals.push((Mech::OperatorTalent,e)),None=>refusals.push((Mech::OperatorTalent,"module ordinary talent host missing".into())),
                                }
                            }
                            if !equipment_mode_plans.contains(&compiled.plan){equipment_mode_plans.push(compiled.plan);}
                            comp_talent_idx.push(ti);
                        },
                        Some(Err(e))=>refusals.push((Mech::OperatorTalent,e)),
                        None=>refusals.push((Mech::OperatorTalent,"module mode candidate projection did not compile".into())),
                    }
                    continue;
                }
                if cand["$equipmentLiteralPartHandled"]==true{comp_talent_idx.push(ti);continue;}
                if cand["$equipmentTokenPartHandled"]==true{comp_talent_idx.push(ti);continue;}
                if let Some(result)=crate::equipment_token_hosts::owner_candidate(cand,game_tag) {
                    match result{Ok(effects)=>{equipment_token_hosts.extend(effects);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,format!("{}: module token owner host: {e}",sc.char_id)))}
                    continue;
                }
                let key=cand["prefabKey"].as_str().map(str::to_string).unwrap_or_else(||(ti+1).to_string());
                if let Some(mut plan)=crate::opcomp::talent_objects(cand,&sc.char_id,&key).and_then(|o|crate::equipment_attack_hosts::compile(cand,o).or_else(||crate::equipment_attack_hosts::compile_native_extra_attack(cand,o)).or_else(||crate::equipment_attack_hosts::compile_native_nearby_death(cand,o)).or_else(||crate::equipment_native_attack_remaining::compile(cand,o))) {
                    match crate::equipment_attack_hosts::bind(&mut plan,self) {
                        Ok(())=>{initial_cost_bonus+=plan.initial_cost;plan.source_talent=Some(ti);equipment_attack_hosts.push(plan);comp_talent_idx.push(ti);},
                        Err(e)=>refusals.push((Mech::OperatorTalent,format!("{}: module attack host: {e}",sc.char_id))),
                    }
                    continue;
                }
                if let Some(mut plan)=crate::opcomp::talent_objects(cand,&sc.char_id,&key).and_then(|o|crate::equipment_talent_hosts::compile(cand,o)) {
                    match crate::equipment_talent_hosts::bind(&mut plan,self,sc) {
                        Ok(())=>{
                            if let Some(id)=&plan.range_override{range=grids(id);}
                            equipment_talent_origins.insert(equipment_talent_hosts.len(), ti);equipment_talent_hosts.push(plan);comp_talent_idx.push(ti);
                        },
                        Err(e)=>refusals.push((Mech::OperatorTalent,format!("{}: module talent host: {e}",sc.char_id))),
                    }
                    continue;
                }
            }
            let equipment_talent=crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank).is_some_and(|c|c["$equipmentResource"].is_string());
            // [STUB substitute talent] Its carrier exists with every skill choice, including before a token skill is active.
            if let Some(cand)=crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank){
                if cand["description"].as_str().is_some_and(|d|d.starts_with("<替身>")){
                    if let crate::opcomp::Route::SmallAText(mut p)=crate::opcomp::route(cand,&sc.char_id,ti,None){
                        if matches!(p.kind,crate::talent_small_a::Kind::DollAura|crate::talent_small_a::Kind::DollGuard|crate::talent_small_a::Kind::DollBurst|crate::talent_small_a::Kind::DollReturnSp){match crate::talent_small_a::bind(&mut p,c,sc,self){Ok(())=>{small_a_talents.push(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,format!("{} ({e})",sc.char_id)))}continue;}
                    }
                }
            }

            // [STUB definition talents] Validate the actual selected skill host before its helper reserves this slot.
            if let Some(cand)=crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank) {
                if let Some(result)=crate::operator_passive_carriers::priority_talent(cand,&sc.char_id,ti,skill_switch.as_ref().map(|(m,n)|(*m,n.as_str()))) {
                    // Reserve the complete native family before every literal/module route.
                    // A missing Host refuses, rather than retaining a partial old formula.
                    comp_talent_idx.push(ti);
                    match result {
                        Ok(plan)=>{if let Some(id)=plan.range_override {range=grids(&id);} comp_talents.extend(plan.abilities);talent_text_diffs.extend(plan.text_diff);},
                        Err(why)=>refusals.push((Mech::OperatorTalent,format!("{}:{ti}: {why}",sc.char_id))),
                    }
                    continue;
                }
                if cand["description"].is_null() {
                    if let crate::opcomp::Route::SmallAText(mut p)=crate::opcomp::route(cand,&sc.char_id,ti,None) {
                        match crate::talent_small_a::bind(&mut p,c,sc,self).and_then(|()|crate::talent_small_a::bind_definition(&p,skill.as_ref())) {
                            Ok(())=>{small_a_talents.push(p);comp_talent_idx.push(ti);},
                            Err(e)=>refusals.push((Mech::OperatorTalent,format!("{}:{} ({e})",sc.char_id,ti))),
                        }
                        continue;
                    }
                }
            }
            // Literal talent owners bind before skill helpers can reserve a whole talent slot.
            if let Some(cand)=crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank as i64){
                if let Some(mut p)=crate::talent_small_c::compile(cand,crate::opcomp::talent_objects(cand,&sc.char_id,&cand["prefabKey"].as_str().map(str::to_string).unwrap_or_else(||(ti+1).to_string()))){
                    match crate::talent_small_c::bind(&mut p,self,sc){Ok(())=>{p.source_talent=Some(ti);small_c_talents.push(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,format!("{}:{} ({e})",sc.char_id,ti)))}
                    continue;
                }
            }
            // Skill helpers may already execute their base talent internally.
            // Upgraded resources cannot be silently reserved or run twice.
            if equipment_talent && skill.as_ref().is_some_and(|s|
                crate::prefab_other_ak::owns_talent(s,ti) || crate::prefab_active_tv_core::owns_talent(s,ti)
                || crate::prefab_active_tv_tokens::owns_talent(s,ti) || crate::prefab_target_cast::owns_talent(s,ti)
                || ti==0 && (crate::prefab_active_tv_attack::owns_first_talent(s) || crate::prefab_active_lp_support::owns_first_talent(s)
                || crate::prefab_active_wz::owns_first_talent(s)
                || s.prefab.as_ref().and_then(|p|p.active_buff_text.as_ref()).and_then(|p|p.lp_special.as_ref()).is_some_and(|p|p.kind==crate::prefab_active_lp_special::Kind::TalentGuard))) {
                refusals.push((Mech::CharPotentialTrustModule,format!("{}: module replacement of skill-owned talent {ti} host pending",sc.char_id)));
                continue;
            }
            if !equipment_talent && skill.as_ref().is_some_and(|s|crate::prefab_other_ak::owns_talent(s,ti)){comp_talent_idx.push(ti);continue;}
            if !equipment_talent && skill.as_ref().is_some_and(|s| crate::prefab_active_tv_core::owns_talent(s,ti) || crate::prefab_active_tv_tokens::owns_talent(s,ti) || ti==0 && crate::prefab_active_tv_attack::owns_first_talent(s) || crate::prefab_target_cast::owns_talent(s,ti)) { comp_talent_idx.push(ti); continue; }
            if !equipment_talent && ti==0 && (skill.as_ref().is_some_and(crate::prefab_active_lp_support::owns_first_talent) || skill.as_ref().is_some_and(crate::prefab_active_wz::owns_first_talent) || skill.as_ref().and_then(|s|s.prefab.as_ref()).and_then(|p|p.active_buff_text.as_ref()).and_then(|p|p.lp_special.as_ref()).is_some_and(|p|p.kind==crate::prefab_active_lp_special::Kind::TalentGuard)) {comp_talent_idx.push(ti);continue;}
            let Some(cand) = crate::optalent::active_candidate(t, sc.evolve_phase as i64, sc.level, sc.potential_rank as i64) else { continue };
            let name = cand["name"].as_str().unwrap_or("");
            // C11-O: the prefab talent objects through the component
            // interpreter own the talent when they compile (opcomp::route).
            match crate::opcomp::route(cand, &sc.char_id, ti, skill_switch.as_ref().map(|(m, n)| (*m, n.as_str()))) {
                crate::opcomp::Route::AttackText(mut p) => {match crate::equipment_attack_hosts::bind(&mut p,self){Ok(())=>{initial_cost_bonus+=p.initial_cost;p.source_talent=Some(ti);equipment_attack_hosts.push(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,format!("{}:{name} ({e})",sc.char_id)))}},
                crate::opcomp::Route::SmallAText(mut p) => {match crate::talent_small_a::bind(&mut p,c,sc,self){Ok(())=>{small_a_talents.push(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,format!("{}:{name} ({e})",sc.char_id)))}},
                crate::opcomp::Route::SmallCText(mut p) => {match crate::talent_small_c::bind(&mut p,self,sc){Ok(())=>{p.source_talent=Some(ti);small_c_talents.push(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,format!("{}:{name} ({e})",sc.char_id)))}},
                crate::opcomp::Route::SmallBText(mut p) => {match crate::talent_small_b::bind(&mut p,self,sc){Ok(())=>{small_b_talents.push(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,format!("{}:{name} ({e})",sc.char_id)))}},
                crate::opcomp::Route::MiscText(mut p) => {match crate::talent_misc::bind(&mut p,c,sc){Ok(())=>{misc_talents.push(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,format!("{}:{name} ({e})",sc.char_id)))}},
                crate::opcomp::Route::AuraText(mut p) => { p.source=sc.char_id.clone(); match crate::talent_aura::bind(&mut p,self,sc.skill_index){Ok(())=>{aura_talents.push(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,format!("{}:{name} ({e})",sc.char_id)))} },
                crate::opcomp::Route::Prefab(tp) => {
                    if let Some(id)=tp.range_override {
                        if self.range_table[&id]["grids"].as_array().is_some(){range=grids(&id);}
                        else{refusals.push((Mech::OperatorTalent,format!("{}:{name}: Talent default range {id} missing",sc.char_id)));}
                    }
                    comp_talents.extend(tp.abilities);
                    comp_talent_idx.push(ti);
                    talent_text_diffs.extend(tp.text_diff.into_iter().map(|d| format!("{}:{name}: {d}", sc.char_id)));
                }
                crate::opcomp::Route::Legacy(crate::optalent::TalentFamily::InitialCost(v)) => initial_cost_bonus += v,
                crate::opcomp::Route::CardCost(v) => card_cost_delta += v,
                crate::opcomp::Route::GlobalText(mut p) => {match crate::talent_global_aura::bind(&mut p,c,sc,self){Ok(())=>{global_talents.push(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,format!("{}:{name} ({e})",sc.char_id)))}},
                crate::opcomp::Route::PassiveText(mut p) => { match crate::talent_passive_buff::bind(&mut p,c,sc,self){Ok(())=>{p.source_talent=Some(ti);passive_talents.push(p);comp_talent_idx.push(ti);},Err(e)=>refusals.push((Mech::OperatorTalent,format!("{}:{name} ({e})",sc.char_id)))} },
                crate::opcomp::Route::Legacy(crate::optalent::TalentFamily::BornSp(v)) => talent_born_sp += v,
                crate::opcomp::Route::Legacy(crate::optalent::TalentFamily::Conditional(ps)) => {
                    for (pi, p) in ps.into_iter().enumerate() {
                        cond_parts.push((format!("talent:{}:{ti}:{pi}", sc.char_id), p));
                    }
                }
                crate::opcomp::Route::Legacy(_) => unreachable!("opcomp::route"),
                crate::opcomp::Route::Refused(l) => refusals.push((Mech::OperatorTalent, format!("{}:{name} ({l})", sc.char_id))),
            }
        }
        // R2: the skill's `talent@` level keys are written into the talent
        // whose Talent object has `_applyBlackboardBySkill`
        // (BattleDataConverter.OverrideTalentBlackboardIfExist,
        // body not read 假设：only that talent takes them). A
        // live (compiled) taker would run without the override, so the skill
        // refuses; a refused taker is already a refusal and the dropped keys
        // are listed with it; a taker not unlocked has nothing to override.
        if let Some(sk) = skill.as_mut() {
            let keys = sk.prefab.as_ref().map(|p| p.talent_keys.clone()).unwrap_or_default();
            if !keys.is_empty() {
                let takes = |cand:&Value,n: &str| crate::opcomp::talent_objects(cand,&sc.char_id,n).is_some_and(|t| t.comps.iter().any(|x| x.kind == "talent" && x.opt_i64("_applyBlackboardBySkill") != 0));
                let mut any = false;
                let mut live = None;
                let mut refused = Vec::new();
                for (ti, t) in c["talents"].as_array().into_iter().flatten().enumerate() {
                    let n = t["candidates"].as_array().and_then(|v| v.first()).and_then(|x| x["prefabKey"].as_str()).map(str::to_string).unwrap_or_else(|| (ti + 1).to_string());
                    let Some(active)=crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank).or_else(||t["candidates"].as_array().and_then(|a|a.first())) else{continue};
                    if !takes(active,&n) {
                        continue;
                    }
                    any = true;
                    let Some(cand) = crate::optalent::active_candidate(t, sc.evolve_phase as i64, sc.level, sc.potential_rank as i64) else { continue };
                    let name = cand["name"].as_str().unwrap_or("").to_string();
                    if comp_talent_idx.contains(&ti) {
                        let literal_override=global_talents.iter().any(|p|p.kind==crate::talent_global_aura::Kind::Dagda&&p.candidate["prefabKey"].as_str()==Some(n.as_str())&&keys.iter().all(|k|k=="prob"||k=="talent@prob"));
                        if !literal_override{live=Some(name);}
                    } else {refused.push(name)}
                }
                if !any {
                    sk.family = crate::skill::Family::Unsupported("talent_keys_without_taker");
                    sk.refusal = Some(format!("talent@ keys {} with no _applyBlackboardBySkill talent", keys.join(",")));
                } else if let Some(name) = live {
                    sk.family = crate::skill::Family::Unsupported("talent_blackboard_override");
                    sk.refusal = Some(format!("talent@ keys {} override live talent {name}: OverrideTalentBlackboardIfExist 0x06013048 not hosted", keys.join(",")));
                } else if !refused.is_empty() {
                    refusals.push((Mech::OperatorTalent, format!("{}:{} [STUB 0x06013048] talent@ keys {} go to the refused talent {}", sc.char_id, sk.skill_id, keys.join(","), refused.join(","))));
                }
            }
        }
        let trait_covered = matches!(trait_family, crate::optalent::TraitFamily::Covered { .. });
        let cost_on_kill = match trait_family {
            _ if skill.as_ref().and_then(|s|s.prefab.as_ref()).and_then(|p|p.other_remaining.as_ref()).is_some_and(|p|p.kind==crate::skill_other_remaining::Kind::Directions)=>0,
            _ if skill.as_ref().is_some_and(crate::prefab_other_ak::owns_trait)=>0,
            crate::optalent::TraitFamily::Covered { cost_on_kill } => cost_on_kill.unwrap_or(0),
            // [STUB Liberator] The literal shared host owns idle ramp/block and skill reset.
            _ if skill.as_ref().and_then(|s|s.prefab.as_ref()).and_then(|p|p.active_buff_text.as_ref()).and_then(|p|p.lp_special.as_ref()).is_some_and(|p|matches!(p.kind,crate::prefab_active_lp_special::Kind::RetainTrait|crate::prefab_active_lp_special::Kind::LiberatorBasic)) => 0,
            // Review round 3: the area trait is the projectile hit plan.
            crate::optalent::TraitFamily::Unsupported(_) if area_trait => 0,
            crate::optalent::TraitFamily::Unsupported(text) => {
                // Review round 1 (F7): a trait outside the text families runs
                // as its prefab trait object (Character._AssignTrait
                // , opcomp::compile_trait) when that compiles.
                let cand = crate::optalent::active_candidate(&c["trait"], sc.evolve_phase as i64, sc.level, sc.potential_rank as i64);
                match cand.and_then(|cand| crate::opcomp::compile_trait(&sc.char_id, cand)) {
                    Some(Ok(tp)) => {
                        comp_talents.extend(tp.abilities);
                        talent_text_diffs.extend(tp.text_diff.into_iter().map(|d| format!("{}:trait: {d}", sc.char_id)));
                    }
                    Some(Err(e)) => refusals.push((Mech::OperatorTrait, format!("{}: {text} (trait prefab: {})", sc.char_id, crate::opcomp::refusal_label(&e)))),
                    None => refusals.push((Mech::OperatorTrait, format!("{}: {text}", sc.char_id))),
                }
                0
            }
        };
        // Review round 1 (F7): UnitMode `_generalAbilities` (attached while
        // the operator is in that mode, opcomp::compile_mode_general); one
        // that does not compile is refused instead of silently dropped.
        for (m, r) in crate::opcomp::compile_mode_general_with_context(&sc.char_id,small_a_talents.iter().any(|p|p.kind==crate::talent_small_a::Kind::DeviceAttack&&p.device.is_some()),Some((self,c,sc,skill.as_ref()))) {
            match r {
                Ok(v) => {comp_talents.extend(v.abilities);equipment_controlled_marks.extend(v.controlled_marks);},
                // UnitMode._generalAbilities attach when the unit enters the
                // mode; a mode that only an unequipped skill enters is never
                // entered, so its abilities cannot refuse the battle.
                Err(_) if crate::operator_mode_aura::mode_of_other_skill(self, c, sc, m) => {}
                Err(e) => refusals.push((Mech::ModeAttack, format!("{}: mode {m} _generalAbilities ({})", sc.char_id, crate::opcomp::refusal_label(&e)))),
            }
        }
        if let Some(p)=skill.as_ref().and_then(|s|s.prefab.as_ref()) {
            comp_talents.extend(p.ready_abilities.iter().cloned());
        }
        let mut equipment_effects=Vec::new();
        let mut equipment_tokens=Default::default();
        let mut equipment_trait_hosts=Vec::new();
        if sc.current_equip.is_some() {
            match self.equipment_tables.get_or_init(||crate::equipment_data::Tables::load(self)).as_ref().map_err(Clone::clone).and_then(|t|t.parts(c,sc,game_tag,&self.character_table,map_data)) {
                Ok(plan)=>{equipment_trait_hosts=plan.trait_hosts;equipment_tokens=plan.tokens;equipment_token_hosts.extend(plan.token_hosts);for p in plan.mode_plans{if !equipment_mode_plans.contains(&p){equipment_mode_plans.push(p);}}equipment_effects=plan.effects;comp_talents.extend(plan.abilities);for (i,p) in plan.parts.into_iter().enumerate(){cond_parts.push((format!("module:{}:{i}",sc.char_id),p));}},
                Err(e)=>refusals.push((Mech::CharPotentialTrustModule,format!("{}: module runtime refused: {e}",sc.char_id))),
            }
        }
        // C10-O skill mode: what the skill mode changes while the operator
        // is in it (C12-O: the mode the skill switches into).
        let mode_ctx = crate::skill::ModeCtx {
            all_blocked: skill_mode.is_some_and(|m| m.all_blocked()) && !default_mode.is_some_and(|m| m.all_blocked()),
            dtype: match (skill_mode.and_then(|m| m.dtype()), default_mode.and_then(|m| m.dtype())) {
                (Some(s), Some(d)) if s != d && profession != "MEDIC" => Some(s),
                _ => None,
            },
        };
        let _ = trait_covered;
        let mut skill_text_diffs = Vec::new();
        let equipment_charge_plan=equipment_charge_talent.and_then(|talent|{
            let result=skill.as_ref().ok_or_else(||"charge talent selected skill absent".to_string()).and_then(|s|crate::equipment_charge_hosts::bind(talent,s,self));
            match result{Ok(p)=>Some(p),Err(e)=>{refusals.push((Mech::OperatorTalent,e));None}}
        });
        if let Some(sk) = &skill {
            if !sk.family.supported() {
                // Uncovered family: the SP bar fills (SpRecovery) but the
                // skill is never cast.
                refusals.push((Mech::SkillCastOther, format!("{}:{} ({})", sc.char_id, sk.skill_id, sk.refusal.as_deref().unwrap_or(sk.family.label()))));
            }
            if let Some(p) = &sk.prefab {
                skill_text_diffs.extend(p.text_diff.iter().map(|d| format!("{}:{}: {d}", sc.char_id, sk.skill_id)));
            }
        }
        // K1: the native BattleCharacterData attributes when the snapshot
        // carries them (device record), else the table interpolation.
        let ba = sc.battle_attributes.as_ref();
        let bf = |name: &str, v: Option<f64>| -> Fp { v.map(Fp::from_data).unwrap_or_else(|| a(name)) };
        // Review round 3b: the normal-attack selector motion masks.
        let attack_motion = (
            crate::opprefab::attack_motion(&sc.char_id, "Default"),
            skill_switch.as_ref().and_then(|(_, n)| crate::opprefab::attack_motion(&sc.char_id, n)),
        );
        for m in std::iter::once("Default").chain(skill_switch.as_ref().map(|(_, n)| n.as_str())) {
            if let Some(e) = crate::opprefab::attack_motion_conflict(&sc.char_id, m) {
                refusals.push((Mech::ModeAttack, format!("{e}; the candidates are not motion-filtered")));
            }
        }
        let base_talent_count = self.character_table[&sc.char_id]["talents"].as_array().map_or(0, Vec::len);
        let talent_effect_items = c["talents"].as_array().into_iter().flatten().enumerate().filter_map(|(ti, t)| {
            let candidate = crate::optalent::active_candidate(t, sc.evolve_phase as i64, sc.level, sc.potential_rank)?;
            let item = if ti < base_talent_count {
                format!("{}#talent{}", sc.char_id, ti + 1)
            } else {
                let equip: Value = serde_json::from_str(sc.current_equip.as_deref()?).ok()?;
                format!("{}#{}#t{}", sc.char_id, equip["key"].as_str()?, candidate["talentIndex"].as_i64()?)
            };
            Some((ti, (candidate.clone(), item)))
        }).collect();
        let mut template = OperatorTemplate {
            level_token_card: None,
            talent_effect_items,
            equipment_talent_origins,
            predefined_attacks: Vec::new(),
            predefined_ranged_extra: Vec::new(),
            unhosted_modes: Default::default(),
            equipment_talent_hosts: equipment_talent_hosts.into_iter().map(std::sync::Arc::new).collect(),
            equipment_token_hosts,
            equipment_attack_hosts,
            equipment_controlled_marks,
            equipment_mode_plans,
            equipment_trait_hosts,
            equipment_family_hosts,
            equipment_charge_plan,
            equipment_tokens,
            equipment_effects,
            support_trait,
            trait_combat,
            summon_trait: crate::trait_summon::compile(c,sc.evolve_phase as i64,sc.level,sc.potential_rank),
            airborne_on_deploy:crate::optalent::trait_text(c).starts_with("部署后起飞") || c["talents"].as_array().into_iter().flatten().filter_map(|t|crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank)).any(|t|t["description"].as_str().is_some_and(|s|s.contains("部署后")&&s.contains("起飞"))),
            default_mode_index,
            default_prior_abnormal: crate::selector_rest_post_sort::prior(&sc.char_id, default_mode_index),
            group_range_input_known_absent: crate::attack_group::default_range_input_known(c, &self.skill_table, skill.as_ref()),
            char_id: sc.char_id.clone(),
            name: c["name"].as_str().unwrap_or("").to_string(),
            melee: c["position"].as_str() == Some("MELEE"),
            profession,
            relic_extra_professions:c["$equipmentExtraProfessions"].as_array().into_iter().flatten().filter_map(|v|v.as_str().map(str::to_string)).collect(),
            max_hp: bf("maxHp", ba.map(|b| b.max_hp)),
            atk: bf("atk", ba.map(|b| b.atk)),
            def: bf("def", ba.map(|b| b.def)),
            res: bf("magicResistance", ba.map(|b| b.magic_resistance)),
            cost: ba.map(|b| b.cost).unwrap_or_else(|| a("cost").floor_int()),
            block_cnt: ba.map(|b| b.block_cnt).unwrap_or_else(|| a("blockCnt").floor_int()),
            base_attack_time: bf("baseAttackTime", ba.map(|b| b.base_attack_time)),
            attack_speed: bf("attackSpeed", ba.map(|b| b.attack_speed)),
            range,
            skill_range: skill.as_ref().and_then(|s| s.range_id.as_deref()).map(grids),
            damage_type,
            fly_first: custom_op.map(|co| co.fly_first).unwrap_or_else(|| c["subProfessionId"].as_str() == Some("fastshot") || desc.contains("优先攻击空中单位")),
            skill,
            refusals,
            sub_profession: c["subProfessionId"].as_str().unwrap_or("").to_string(),
            evolve_phase: sc.evolve_phase,
            sp_recovery: {
                let v = bf("spRecoveryPerSec", ba.and_then(|b| b.sp_recovery_per_sec));
                if v == Fp::ZERO { Fp::ONE } else { v }
            },
            initial_cost_bonus,
            card_cost_delta,
            talent_born_sp,
            cost_on_kill,
            cond_parts,
            all_blocked: default_mode.is_some_and(|m| m.all_blocked()),
            split_skill_unscaled: skill_mode.is_some_and(|m| m.combat_split() && m.trait_atk_scale <= 0.0)||crate::equipment_wave48_c::skill_unscaled(c,sc),
            combat_split: default_mode.filter(|m| m.combat_split() && c["profession"].as_str() != Some("MEDIC")).map(|m| {
                // `_attack` atk scale: trait blackboard atk_scale, else the
                // UpdateAtkScaleByTraitData default, else 1.
                let tb = c["trait"]["candidates"].as_array().and_then(|a| a.last()).map(|x| crate::skill::blackboard(&x["blackboard"])).unwrap_or_default();
                let k = if m.trait_atk_scale > 0.0 { tb.get("atk_scale").copied().unwrap_or(m.trait_atk_scale) } else { 1.0 };
                (Fp::from_data(k), m.dtype().unwrap_or(DamageType::Physical), match m.combat_damage_type { 2 => DamageType::Magical, 3 => DamageType::True, _ => DamageType::Physical })
            }),
            skill_mode: mode_ctx,
            stars: crate::opcombo::stars(c),
            comp_talents,
            passive_talents: passive_talents.into(),
            small_a_talents: small_a_talents.into(),
            small_b_talents: small_b_talents.into(),
            misc_talents,
            small_c_talents: small_c_talents.into(),
            aura_talents,
            global_talents,
            talent_text_diffs,
            comp_talent_idx,
            skill_switch,
            skill_text_diffs,
            battle_attrs: ba.is_some(),
            predefined: false,
            has_combat: (default_mode.is_some_and(|m| !m.combat_class.is_empty()), skill_mode.is_some_and(|m| !m.combat_class.is_empty())),
            respawn_time: a("respawnTime").floor_int(),
            respawn_time_data: ba.and_then(|b| b.respawn_time),
            withdraw_ratio: operator_withdraw_ratio(&sc.char_id),
            attack_hits: op_hits.plan.ok().flatten(),
            area_melee,
            attack_motion,
        };
        // Review round 5: an operator skill whose CastSkill casts a root
        // ActiveAbilityWrapper (/bd/be/b5) compiles through the
        // wrapped-skill host shared with predefined tokens
        // (trap_runtime::compile_operator_wrapped_skill). On a refusal the
        // template is left exactly as before and the wrapper reason
        // replaces the text-family label.
        let wrapped = template.skill.as_ref().filter(|s| !s.family.supported())
            .and_then(|s| s.prefab_id.as_deref().and_then(crate::operator_wrapped_skills::skill).map(|raw| (s.skill_id.clone(), raw)));
        if let (Some((sid, raw)), Some(lv)) = (wrapped, selected_level.as_ref()) {
            let (old_skill, old_switch, old_refusals, old_n) = (template.skill.clone(), template.skill_switch.clone(), template.refusals.clone(), template.comp_talents.len());
            if let Err(e) = crate::trap_runtime::compile_operator_wrapped_skill(&sid, lv, &mut template, raw) {
                template.skill = old_skill;
                template.skill_switch = old_switch;
                template.comp_talents.truncate(old_n);
                template.refusals = old_refusals;
                let head = format!("{}:{} (", sc.char_id, sid);
                template.refusals.retain(|(m, d)| !(*m == Mech::SkillCastOther && d.starts_with(&head)));
                template.refusals.push((Mech::SkillCastOther, format!("{}:{} (ActiveAbilityWrapper route: {e})", sc.char_id, sid)));
            } else {
                template.skill_range = template.skill.as_ref().and_then(|s| s.range_id.as_deref()).map(grids);
            }
        }
        if let Err(e)=crate::skill_root_inputs::assign_subtalents(&mut template,c,sc){
            template.refusals.push((Mech::OperatorTalent,e));
        }
        if let Some(level)=selected_level.as_ref(){
            if let Err(error)=crate::burst_attack::bind(&mut template,level){
                if let Some(skill)=template.skill.as_mut(){skill.family=crate::skill::Family::Unsupported("native_burst_host");skill.refusal=Some(error.clone());}
                template.refusals.push((Mech::SkillCastOther,error));
            }
        }
        // [STUB AutoLoadBoxRange] Alchemy's description makes this range
        // expansion passive, including deployment and skill downtime.
        if template.skill.as_ref().and_then(|s|s.prefab.as_ref()).and_then(|p|p.area_lifetime.as_deref()).is_some_and(|p|matches!(p,crate::area_lifetime::Plan::Alchemy{..})) {
            if let Some(range)=template.skill_range.as_ref(){template.range=range.clone();}
        }
        if let Some(p)=template.small_c_talents.iter().find(|p|p.kind==crate::talent_small_c::Kind::DamageSlow){template.skill_range=p.skill_grids.clone();}
        Ok(template)
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod env_global_buff_source_tests {
    use super::*;
    use crate::battle::{ Battle, BattleOpts};

    use crate::event::NullSink;
    use serde_json::json;

    #[test]
    fn rune_global_initialized_producer_preserves_existing_rows_and_source_identity() {
        let mut rows=vec![json!({"prefabKey":"existing","source":null})];
        let mut sources=Vec::new();
        let raw=json!({"key":"env_gbuff_new","professionMask":1023,"buildableMask":3,
            "blackboard":[{"key":"key","value":0.,"valueStr":"deploy_damage"},
                {"key":"hp_ratio","value":0.5,"valueStr":null}]});
        append_env_global_buff_new(&raw,None,&mut rows,&mut sources).unwrap();
        assert_eq!(rows.len(),2);assert_eq!(rows[0]["prefabKey"],"existing");
        assert_eq!(rows[1]["source"],json!({"rune":0}));
        assert_eq!(sources[0].global_data.as_ref(),Some(&rows[1]));
        let before=rows.clone();
        assert!(append_env_global_buff_new(&json!({"blackboard":null}),None,&mut rows,&mut sources).is_err());
        assert_eq!(rows,before,"missing inputs must not synthesize a successful producer");
    }

    #[test]
    fn rune_global_real_level_source_reaches_initialized_global_callback() {
        let d = crate::c10e_tests::data().expect("source gamedata is required");
        let s = crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_3-5", "rogue_1");
        let b = Battle::new_with(d, &s, NullSink, true, BattleOpts::default()).expect("source level");
        assert!(b.level.global_buffs.iter().any(|r| r["prefabKey"] == "deploy_damage"));
        assert!(b.level_global_specs.iter().any(|sp| sp.key.eq_ignore_ascii_case("deploy_damage")));
        assert!(!b.refused.iter().any(|(m,why)|*m==Mech::RuneOther && why.starts_with("env_gbuff_new:")),"{:?}",b.refused);
        let source=&b.level.global_runes[0];
        let global=source.global_id.expect("OnGlobalBuffInit must retain the real initialized object");
        assert_eq!(b.level_global_specs[global].rune_source,Some(0));
        assert!(source.switchable);
    }

}

#[cfg(all(test, feature = "repo-tests"))]
mod enemy_attribute_default_tests {
    use super::*;
    use serde_json::json;

    #[test]
    // TEXT EnemyDatabase skills "各阶段施放存续先兆": a level override changes its named skill while later modes retain their own authored parameters.
    fn skill_delta_keeps_unmentioned_skills_and_replaces_the_authored_row() {
        let row = |key, interval| json!({"prefabKey":key,"spCost":180,
            "blackboard":[{"key":"interval","value":interval}]});
        let mut skills = vec![];
        apply_enemy_skills(&mut skills, Some(&json!([row("first",3.5),row("second",6.0)])));
        let changed = json!({"prefabKey":"first","spCost":2,
            "blackboard":[{"key":"duration","value":30.0}]});
        apply_enemy_skills(&mut skills, Some(&json!([changed.clone()])));
        assert_eq!(skills,vec![changed,row("second",6.0)]);
        assert!(skills[0]["blackboard"].as_array().unwrap().iter().all(|v|v["key"]!="interval"),
            "an override row is not patched from a different skill's blackboard");
        apply_enemy_skills(&mut skills,Some(&json!([])));
        apply_enemy_skills(&mut skills,None);
        assert_eq!(skills.len(),2);
    }

    #[test]
    // TEXT enemy_2092_skzamy DeepBreath.interval "逐渐消灭所有场地及其上单位": the real RO4 stage's first-skill override preserves 3.5/6-second later-mode intervals.
    fn real_seal_stage_retains_all_mode_skill_boards() {
        let data=crate::c10e_tests::data().unwrap();
        let mut snap=crate::c13_tests::basic();
        snap.level_id="Obt/Roguelike/RO4/level_rogue4_b-9".into();
        let level=Level::load(data,&snap).unwrap();
        let t=level.enemies.iter().find(|t|t.prefab=="enemy_2092_skzamy").unwrap();
        for (mode,interval,duration,sp) in [(1,2.,30,2),(2,3.5,35,180),(3,6.,60,180),(4,6.,60,280)] {
            let path=format!("enemy_2092_skzamy/Modes/s{mode}/Body/Skills/DeepBreathS{mode}");
            let plan=crate::enemy_casting_buff::compile_component(t,&path).unwrap();
            assert_eq!(plan.duration,Fp::from_int(duration));
            assert_eq!(plan.sp_cost,Fp::from_int(sp));
            let graph=plan.during.iter().flat_map(|b|&b.buffs).find(|b|b.key=="enemy_amiy[inform_env_sys]").unwrap().graph.as_ref().unwrap();
            assert!(graph.ops(crate::nodes::Ev::BuffStart).unwrap().iter().any(|op|
                matches!(op,crate::nodes::Op::CastingSeal(p) if matches!(p.as_ref(),crate::enemy_casting_seal::Plan::Start{interval:i,..} if *i==Fp::from_data(interval)))));
        }
    }

    /// EN-sgbow-1 / EN-sgbdg-1: undefined `attributes.<name>` take the
    /// `AttributesData..ctor` default, not the serialized
    /// placeholder `m_value`; a defined later level / overwrite still wins.
    #[test]
    fn undefined_enemy_attributes_take_the_attributes_data_ctor_default() {
        let levels = vec![
            json!({"level":0,"enemyData":{"attributes":{
                "attackSpeed":{"m_defined":false,"m_value":0.0},
                "moveSpeed":{"m_defined":false,"m_value":0.0},
                "baseAttackTime":{"m_defined":false,"m_value":0.0},
                "maxHp":{"m_defined":false,"m_value":0},
                "atk":{"m_defined":true,"m_value":330},
                "blockCnt":{"m_defined":false,"m_value":0}}}}),
            json!({"level":1,"enemyData":{"attributes":{"attackSpeed":{"m_defined":true,"m_value":80.0}}}}),
        ];
        let none = json!({});
        assert_eq!(pick_enemy_attribute(&levels, 0, &none, "attackSpeed"), 100.0);
        assert_eq!(pick_enemy_attribute(&levels, 0, &none, "moveSpeed"), 1.0);
        assert_eq!(pick_enemy_attribute(&levels, 0, &none, "baseAttackTime"), 1.0);
        assert_eq!(pick_enemy_attribute(&levels, 0, &none, "maxHp"), 100.0);
        assert_eq!(pick_enemy_attribute(&levels, 0, &none, "blockCnt"), 1.0);
        assert_eq!(pick_enemy_attribute(&levels, 0, &none, "atk"), 330.0);
        assert_eq!(pick_enemy_attribute(&levels, 0, &none, "def"), 0.0);
        assert_eq!(pick_enemy_attribute(&levels, 1, &none, "attackSpeed"), 80.0);
        let ow = json!({"attributes":{"attackSpeed":{"m_defined":true,"m_value":50.0}}});
        assert_eq!(pick_enemy_attribute(&levels, 1, &ow, "attackSpeed"), 50.0);
        let ow_undef = json!({"attributes":{"attackSpeed":{"m_defined":false,"m_value":7.0}}});
        assert_eq!(pick_enemy_attribute(&levels, 0, &ow_undef, "attackSpeed"), 100.0);
    }

    /// The real DB row of EN-sgbow-1: enemy_1278_sgbow level 0 has no defined
    /// attackSpeed -> template attack_speed 100.
    #[test]
    fn sgbow_template_attack_speed_is_100() {
        let d = crate::c10e_tests::data().expect("source gamedata is required");
        let t = enemy_template(d, "enemy_1278_sgbow", 0, &json!({}), &[]).unwrap();
        assert_eq!(t.attack_speed, Fp::from_int(100));
    }

    #[test]
    fn combat_disarm_immunity_inherits_but_rejects_malformed_defined_values() {
        let field=|defined,value|json!({"attributes":{"disarmedCombatImmune":{"m_defined":defined,"m_value":value}}});
        let levels=vec![json!({"level":0,"enemyData":field(true,json!(true))}),
                        json!({"level":1,"enemyData":field(false,json!(false))})];
        assert!(pick_enemy_bool_attribute(&levels,1,&Value::Null,"disarmedCombatImmune").unwrap());
        assert!(!pick_enemy_bool_attribute(&levels,1,&field(true,json!(false)),"disarmedCombatImmune").unwrap());
        assert!(!pick_enemy_bool_attribute(&[],0,&field(false,json!(true)),"disarmedCombatImmune").unwrap());
        for bad in [Value::Null,json!("unknown"),json!(3)] {
            assert!(pick_enemy_bool_attribute(&levels,1,&field(true,bad),"disarmedCombatImmune").unwrap_err().contains("malformed"));
        }
    }
}

/// Classify a serialized level tile key into a core [`TileKind`].
pub fn classify_tile_key(key: &str) -> TileKind {
    match key {
        "tile_start" => TileKind::Start,
        "tile_end" => TileKind::End,
        "tile_road"
        | "tile_wall"
        | "tile_floor"
        | "tile_forbidden"
        | "tile_fence"
        | "tile_fence_bound"
        | "tile_empty"
        | "tile_flystart"
        | "tile_ftstart"
        | "tile_dygmny_1"
        | "tile_dygmny_2"
        | "tile_dygmny_3" => TileKind::Plain,
        _ => TileKind::Unsupported,
    }
}
