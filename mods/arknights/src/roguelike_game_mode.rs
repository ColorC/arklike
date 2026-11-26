//! [STUB RoguelikeDuelGameMode / RoguelikeDeifyGameMode] The two roguelike
//! game modes that open with a choose stage (rule-spec spec:
//! GameModeFactory.RoguelikeDuelGameMode -,
//! RoguelikeDeifyGameMode -, and the Duel* /
//! RoguelikeDeifyMode* nodes -).
//!
//! Duel (狭路相逢, "选择对手进行战斗，失败不会扣除目标生命值，在限定时间内
//! 击败越难的对手将会获得更好的奖励"): in the choose stage (0) cards cost
//! nothing and respawn at once; an operator put on a wall in front of a
//! cage chooses the caged enemy (DuelSyncChosenInfoToGameMode). The start
//! button (ReceiveUIBtnStartConfirm) hides every card but the chosen
//! operators' and withdraws everyone; the game_config buff then turns the
//! stage to READY (1), moves the placeable area and the camera; the battle
//! stage (2) clears the cages and summons each chosen enemy on the "Walk"
//! branch route. The duel ends by the stage timer (maxPlayTime, draw), all
//! summoned enemies gone (win) or one reaching the exit (lose); life points
//! never change (OnApplyingGlobalModifier cancels LIFE_POINT).
//!
//! Deify (明烛台): choose stage (0) with free cards and no natural cost;
//! an operator overlapping a candle trap registers as chosen; the start
//! button removes the card buffs and switches every candle to its battle
//! mode; the battle stage (1) lasts maxPlayTime and ends completed when a
//! chosen operator is still on the field, failed otherwise.
use crate::battle::{Battle, Outcome};
use crate::event::{Kind, Payload, Sink};
use crate::fp::Fp;
use crate::nodes::{BbRef, Role};
use crate::systems::nodes::Ctx;
use crate::world::{Uid, World};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const NODE_KINDS: &[&str] = &[
    "DuelInitDuelMode",
    "DuelModifyPlaceAreaData",
    "DuelCheckConvertToBattleStage",
    "DuelCheckChosenEnemiesEqualZero",
    "DuelSyncChosenInfoToGameMode",
    "DuelMoveCamera",
    "RoguelikeDuelModeCheckStage",
    "RoguelikeDeifyModeCheckStage",
    "RoguelikeDeifyModeRegisterChosenCharacter",
    "RoguelikeDeifyModeRegisterDeifyTrap",
    "SetCostIncreaseTime",
    "CheckHasCharacterInRange",
    "SetTilesEnableOverlap",
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    /// DuelInitDuelMode: bb `is_duel_2v2` 0 -> Single, else Double.
    DuelInit { double: BbRef },
    /// DuelModifyPlaceAreaData -> ModifyPlaceAreaData(bb):
    /// `tile_col_begin` / `tile_col_end` of the running buff.
    DuelArea { begin: BbRef, end: BbRef },
    /// DuelCheckConvertToBattleStage -> CheckConvertBattleStage.
    DuelConvert,
    /// DuelCheckChosenEnemiesEqualZero.
    DuelChosenZero,
    /// DuelSyncChosenInfoToGameMode: the range box (bb
    /// `range_id`, else `_rangeId`) around the target.
    DuelSync { source: Role, range: String },
    /// DuelMoveCamera: camera only, returns true; the UI plugin's
    /// camera-move completion (event 6) starts the battle stage.
    DuelCamera,
    /// RoguelikeDuelModeCheckStage / RoguelikeDeifyModeCheckStage
    /// : gameStage == the node's stage.
    DuelStage(u8),
    DeifyStage(u8),
    /// RoguelikeDeifyModeRegisterChosenCharacter /...DeifyTrap
    /// : the target joins the mode's list (no duplicates).
    DeifyChar(Role),
    DeifyTrap(Role),
    /// SetCostIncreaseTime: BattleController.SetCostIncreaseTime(bb key, else
    /// the literal).
    CostTime { value: BbRef, fallback: f64 },
    /// CheckHasCharacterInRange: a Character (`_excludeTrapAndToken`) in the
    /// range box around the target, the target itself excluded by
    /// `_excludeTarget`.
    HasCharacter { at: Role, range: String, exclude_target: bool, exclude_trap_token: bool },
    /// SetTilesEnableOverlap: the source's (root) tile accepts an operator
    /// on top of it.
    EnableOverlap { source: Role },
}

fn stage(v: &Value, names: &[&str]) -> Result<u8, String> {
    let s = v["gameStage"].as_str().ok_or("game mode CheckStage gameStage missing")?;
    names.iter().position(|n| *n == s).map(|i| i as u8).ok_or_else(|| format!("game mode CheckStage stage {s}"))
}

pub(crate) fn compile(class: &str, a: &Value, bb: &dyn Fn(&str) -> Option<f64>, bb_str: &dyn Fn(&str) -> Option<String>) -> Result<Plan, String> {
    let range = |what: &str| -> Result<String, String> {
        bb_str("range_id").or_else(|| a["_rangeId"].as_str().filter(|s| !s.is_empty()).map(str::to_string)).ok_or_else(|| format!("{what} range id missing"))
    };
    Ok(match class {
        "DuelInitDuelMode" => Plan::DuelInit { double: crate::nodes::bbref("is_duel_2v2", bb) },
        "DuelModifyPlaceAreaData" => Plan::DuelArea { begin: crate::nodes::bbref("tile_col_begin", bb), end: crate::nodes::bbref("tile_col_end", bb) },
        "DuelCheckConvertToBattleStage" => Plan::DuelConvert,
        "DuelCheckChosenEnemiesEqualZero" => Plan::DuelChosenZero,
        "DuelSyncChosenInfoToGameMode" => Plan::DuelSync { source: crate::nodes::role(&a["_sourceType"], "DuelSyncChosenInfoToGameMode _sourceType")?, range: range("DuelSyncChosenInfoToGameMode")? },
        "DuelMoveCamera" => Plan::DuelCamera,
        "RoguelikeDuelModeCheckStage" => Plan::DuelStage(stage(a, &["STAGE_CHOSEN", "STAGE_READY", "STAGE_BATTLE"])?),
        "RoguelikeDeifyModeCheckStage" => Plan::DeifyStage(stage(a, &["STAGE_CHOSEN", "STAGE_BATTLE"])?),
        "RoguelikeDeifyModeRegisterChosenCharacter" => Plan::DeifyChar(crate::nodes::role(&a["_target"], "RoguelikeDeifyModeRegisterChosenCharacter _target")?),
        "RoguelikeDeifyModeRegisterDeifyTrap" => Plan::DeifyTrap(crate::nodes::role(&a["_target"], "RoguelikeDeifyModeRegisterDeifyTrap _target")?),
        "SetCostIncreaseTime" => {
            let key = a["_blackboardKey"].as_str().unwrap_or("");
            let value = if key.is_empty() { BbRef::Lit(None) } else { crate::nodes::bbref(key, bb) };
            Plan::CostTime { value, fallback: a["_costIncreaseTime"].as_f64().ok_or("SetCostIncreaseTime _costIncreaseTime missing")? }
        }
        "CheckHasCharacterInRange" => Plan::HasCharacter {
            at: crate::nodes::role(&a["_targetType"], "CheckHasCharacterInRange _targetType")?,
            range: range("CheckHasCharacterInRange")?,
            exclude_target: a["_excludeTarget"] == true,
            exclude_trap_token: a["_excludeTrapAndToken"] == true,
        },
        "SetTilesEnableOverlap" => {
            if a["_onlyRootTile"] != true {
                return Err("SetTilesEnableOverlap: only the root tile form is hosted".into());
            }
            Plan::EnableOverlap { source: crate::nodes::role(&a["_sourceType"], "SetTilesEnableOverlap _sourceType")? }
        }
        other => return Err(format!("game mode node {other}")),
    })
}

impl Plan {
    pub(crate) fn range_ids(&self) -> Vec<String> {
        match self {
            Plan::DuelSync { range, .. } | Plan::HasCharacter { range, .. } => vec![range.clone()],
            _ => Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Default,
    Duel,
    Deify,
}

/// Duel stages (RoguelikeDuelGameMode.GameStage) and Deify stages.
pub(crate) const DUEL_CHOSEN: u8 = 0;
pub(crate) const DUEL_READY: u8 = 1;
pub(crate) const DUEL_BATTLE: u8 = 2;
pub(crate) const DEIFY_BATTLE: u8 = 1;

#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    pub mode: Mode,
    /// RoguelikeGameMode.get_gold (RVA L144-145) returns
    /// m_input.meta.gold: the battle-start input, constant during battle
    /// (no in-battle writer; GOLD_STEAL is only a toast, RVA ).
    pub gold: Option<u32>,
    pub stage: u8,
    /// Duel duelMode (+0x74): Double needs two chosen enemies.
    pub double: bool,
    /// Duel battleAreaBegin / End (+0x58 / +0x5c): placeable columns.
    pub area: Option<(i32, i32)>,
    /// maxPlayTime (+0x60) and chooseTime (+0x68).
    pub max_time: Fp,
    pub choose_time: Fp,
    /// Duel receiveUIBtnStartConfirm (+0xa0) / chosenSync (+0xa1).
    pub confirmed: bool,
    pub sync: bool,
    /// The choose-stage card buffs (cost -999, respawn -999) are on.
    pub card_buffs: bool,
    pub chosen_enemies: Vec<Uid>,
    pub chosen_chars: Vec<Uid>,
    pub chosen_cols: Vec<i32>,
    pub summoned: Vec<Uid>,
    pub deify_traps: Vec<Uid>,
    /// Card templates hidden by the start button.
    pub hidden: BTreeSet<usize>,
    /// Tile index -> the Trap an operator stands on top of.
    pub under: BTreeMap<usize, Uid>,
    /// Deify SetTilesEnableOverlap tiles.
    pub overlap_tiles: BTreeSet<usize>,
    pub ui: Vec<crate::snapshot::UiOrder>,
    pub finish: Option<Outcome>,
    /// duelBattleResult / battleResult: 1 lose, 2 draw (deify: completed),
    /// 3 win.
    pub result: u8,
}

/// [STUB GameModeFactory] The client picks the game mode from the map
/// node: a DUEL node (roguelike_topic_table nodeTypeData.DUEL, nodeType
/// 262144) opens the duel mode; the snapshot does not carry the node, and
/// every DUEL node stage is named `ro#_duel_#`. The deify stages are the
/// topic's `modules.<topic>.candle.candleBattleStageIdList`.
pub(crate) fn mode_of(data: &crate::data::GameData, snap: &crate::snapshot::Snapshot) -> Mode {
    if snap.stage_id.contains("_duel_") {
        return Mode::Duel;
    }
    static CANDLE: std::sync::OnceLock<BTreeMap<String, Vec<String>>> = std::sync::OnceLock::new();
    let lists = CANDLE.get_or_init(|| {
        let mut out = BTreeMap::new();
        if let Ok(t) = data.roguelike_topic_table() {
            if let Some(m) = t["modules"].as_object() {
                for (topic, v) in m {
                    if let Some(ids) = v["candle"]["candleBattleStageIdList"].as_array() {
                        out.insert(topic.clone(), ids.iter().filter_map(|s| s.as_str().map(str::to_string)).collect());
                    }
                }
            }
        }
        out
    });
    if lists.get(&snap.roguelike_input.meta.topic_id).is_some_and(|ids| ids.contains(&snap.stage_id)) {
        return Mode::Deify;
    }
    Mode::Default
}

impl State {
    pub(crate) fn new(mode: Mode, snap: &crate::snapshot::Snapshot, level: &crate::data::Level) -> Self {
        let mut ui = snap.ui_script.clone();
        ui.sort_by_key(|o| o.tick);
        let gold = snap.roguelike_input.meta.rest.get("gold")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok());
        State { mode, gold, sync: true, card_buffs: mode != Mode::Default, max_time: level.options.max_play_time, ui, ..Default::default() }
    }
}

impl<S: Sink> Battle<S> {
    /// Read-only view of the roguelike game mode (tests / reports).
    pub fn game_mode_summary(&self) -> Value {
        let g = &self.game_mode;
        serde_json::json!({
            "mode": format!("{:?}", g.mode), "stage": g.stage, "double": g.double, "area": g.area,
            "confirmed": g.confirmed, "sync": g.sync, "card_buffs": g.card_buffs,
            "chosen_enemies": g.chosen_enemies.len(), "chosen_chars": g.chosen_chars.len(),
            "summoned": g.summoned.len(), "deify_traps": g.deify_traps.len(),
            "hidden_cards": g.hidden.len(), "result": g.result,
        })
    }

    /// Read the same native stage/button predicates used by uiScript. Selection
    /// itself remains ordinary deployment on the wall/candle, not a second API.
    pub(crate) fn game_mode_session_state(&self) -> Value {
        let g = &self.game_mode;
        let mut state = self.game_mode_summary();
        let waiting = g.mode != Mode::Default && g.stage == 0 && !g.confirmed
            && self.outcome.is_none();
        let enabled = match g.mode {
            Mode::Duel => self.duel_start_enabled(),
            Mode::Deify => g.stage == 0,
            Mode::Default => false,
        };
        state["pending_confirmation"] = if waiting {
            serde_json::json!({"type":if g.mode == Mode::Duel {"duel_start"} else {"deify_start"},
                "options":[{"action":"START_CONFIRM","enabled":enabled}]})
        } else { Value::Null };
        state["selection"] = serde_json::json!({"enemy_uids":g.chosen_enemies,
            "character_uids":g.chosen_chars,"trap_uids":g.deify_traps,"columns":g.chosen_cols});
        state["queued_ui"] = serde_json::to_value(&g.ui).unwrap();
        state
    }

    pub(crate) fn game_mode_check_ui_action(&self, action: &str) -> Result<(), String> {
        if action != "START_CONFIRM" { return Err("unknown_ui_action".into()); }
        let g = &self.game_mode;
        if g.mode == Mode::Default || g.stage != 0 || g.confirmed {
            return Err("ui_confirmation_not_available".into());
        }
        Ok(())
    }

    fn gm_cell(&self, u: Uid) -> crate::data::Cell {
        match self.world.op[u as usize].as_ref() {
            Some(o) => o.tile,
            None => World::cell_of(self.world.pos[u as usize]),
        }
    }

    /// TOKEN (0x100) / TRAP (0x80) profession cards and units are not the
    /// mode's Characters.
    fn gm_is_character(&self, u: Uid) -> bool {
        let m = &self.world.unit_meta[u as usize];
        self.world.alive[u as usize] && self.world.op[u as usize].is_some() && m.native_kind == "Character" && m.token_host.is_none()
    }

    fn gm_log(&mut self, what: &str) {
        if !S::ENABLED {
            return;
        }
        let (mode, stage, chosen) = (format!("{:?}", self.game_mode.mode), self.game_mode.stage, self.game_mode.chosen_enemies.len());
        let what = what.to_string();
        self.emit(Kind::ExtraBattleInfo, None, None, || Payload::Raw {
            logic: serde_json::json!({"reason": "game_mode", "event": what, "mode": mode}).as_object().unwrap().clone(),
            pre: serde_json::Map::new(),
            post: serde_json::json!({"stage": stage, "chosen_enemies": chosen}).as_object().unwrap().clone(),
        });
    }

    /// Init (Duel ctor + Init: stage CHOSEN, maxPlayTime; Deify
    /// Init -> InitGameStartStage: stage CHOSEN, SetCostIncreaseTime(0)).
    pub(crate) fn game_mode_init(&mut self) {
        if self.game_mode.mode == Mode::Deify {
            self.level.options.cost_increase_time = Fp::ZERO;
        }
    }

    pub(crate) fn run_game_mode_op(&mut self, cx: &Ctx, p: &Plan) -> bool {
        match self.game_mode_execute(cx, p) {
            Ok(v) => v,
            Err(why) => {
                self.refuse(crate::backend::Mech::Component, format!("[STUB game mode] {why}"));
                false
            }
        }
    }

    fn game_mode_execute(&mut self, cx: &Ctx, p: &Plan) -> Result<bool, String> {
        let mode = self.game_mode.mode;
        let need = |m: Mode| if mode == m { Ok(()) } else { Err(format!("{p:?} outside its game mode ({mode:?})")) };
        let bb = |b: &Self, r: BbRef| -> Option<f64> {
            match r {
                BbRef::Lit(v) => v.map(f64::from),
                BbRef::Rt(_) => cx.buff.and_then(|id| b.bb_get(id, r)).map(f64::from),
            }
        };
        match p {
            Plan::DuelInit { double } => {
                need(Mode::Duel)?;
                self.game_mode.double = bb(self, *double).unwrap_or(0.0) != 0.0;
                Ok(true)
            }
            Plan::DuelArea { begin, end } => {
                need(Mode::Duel)?;
                let (Some(b), Some(e)) = (bb(self, *begin), bb(self, *end)) else { return Err("DuelModifyPlaceAreaData tile_col_begin/end missing".into()) };
                self.game_mode.area = Some((b as i32, e as i32));
                Ok(true)
            }
            Plan::DuelConvert => {
                need(Mode::Duel)?;
                // CheckConvertBattleStage: a confirmed choose stage turns READY.
                if self.game_mode.confirmed && self.game_mode.stage == DUEL_CHOSEN {
                    self.game_mode.stage = DUEL_READY;
                    self.gm_log("stage_ready");
                    return Ok(true);
                }
                Ok(self.game_mode.confirmed)
            }
            Plan::DuelChosenZero => {
                need(Mode::Duel)?;
                Ok(self.game_mode.chosen_enemies.is_empty())
            }
            Plan::DuelSync { source, range } => {
                need(Mode::Duel)?;
                let Some(at) = self.node_role(cx, *source) else { return Ok(false) };
                let grids = self.range_grids.get(range).cloned().ok_or_else(|| format!("DuelSyncChosenInfoToGameMode range {range} missing"))?;
                let centre = self.gm_cell(at);
                let inside = |c: crate::data::Cell| grids.iter().any(|&(dr, dc)| centre.row + dr == c.row && centre.col + dc == c.col);
                let foes: Vec<Uid> = self.live_enemies.iter().chain(self.world.neutral_units.iter()).copied()
                    .filter(|&u| self.world.alive[u as usize] && inside(World::cell_of(self.world.pos[u as usize]))).collect();
                for u in foes {
                    if !self.game_mode.chosen_enemies.contains(&u) {
                        self.game_mode.chosen_enemies.push(u);
                    }
                }
                let chars: Vec<Uid> = self.live_ops.iter().copied().filter(|&u| self.gm_is_character(u) && inside(self.gm_cell(u))).collect();
                for u in chars {
                    if !self.game_mode.chosen_chars.contains(&u) {
                        self.game_mode.chosen_chars.push(u);
                    }
                }
                // SetChosenGroupId (the wall's skill blackboard group_id) only
                // picks the reward tier: no battle effect.
                self.game_mode.sync = true;
                self.gm_log("chosen_sync");
                Ok(true)
            }
            Plan::DuelCamera => {
                need(Mode::Duel)?;
                // [STUB RoguelikeDuelUIPlugin._OnStartMoveCamera] The camera
                // move's completion callback (event 6) starts the battle; the
                // move itself has no battle effect, so it completes at once.
                if self.game_mode.stage == DUEL_READY {
                    self.duel_battle_start()?;
                }
                Ok(true)
            }
            Plan::DuelStage(s) => {
                need(Mode::Duel)?;
                Ok(self.game_mode.stage == *s)
            }
            Plan::DeifyStage(s) => {
                need(Mode::Deify)?;
                Ok(self.game_mode.stage == *s)
            }
            Plan::DeifyChar(r) => {
                need(Mode::Deify)?;
                let Some(u) = self.node_role(cx, *r) else { return Ok(false) };
                if self.game_mode.chosen_chars.contains(&u) {
                    return Ok(false);
                }
                self.game_mode.chosen_chars.push(u);
                Ok(true)
            }
            Plan::DeifyTrap(r) => {
                need(Mode::Deify)?;
                let Some(u) = self.node_role(cx, *r) else { return Ok(false) };
                if self.game_mode.deify_traps.contains(&u) {
                    return Ok(false);
                }
                self.game_mode.deify_traps.push(u);
                Ok(true)
            }
            Plan::CostTime { value, fallback } => {
                let v = bb(self, *value).unwrap_or(*fallback);
                if !v.is_finite() || v < 0.0 {
                    return Err(format!("SetCostIncreaseTime {v}"));
                }
                self.level.options.cost_increase_time = Fp::from_data(v);
                Ok(true)
            }
            Plan::HasCharacter { at, range, exclude_target, exclude_trap_token } => {
                let Some(t) = self.node_role(cx, *at) else { return Ok(false) };
                let grids = self.range_grids.get(range).cloned().ok_or_else(|| format!("CheckHasCharacterInRange range {range} missing"))?;
                let centre = self.gm_cell(t);
                let hit = self.live_ops.iter().copied().any(|u| {
                    if !self.world.alive[u as usize] || (*exclude_target && u == t) {
                        return false;
                    }
                    if *exclude_trap_token && !self.gm_is_character(u) {
                        return false;
                    }
                    let c = self.gm_cell(u);
                    grids.iter().any(|&(dr, dc)| centre.row + dr == c.row && centre.col + dc == c.col)
                });
                Ok(hit)
            }
            Plan::EnableOverlap { source } => {
                let Some(u) = self.node_role(cx, *source) else { return Ok(false) };
                let c = self.gm_cell(u);
                if self.level.tile(c).is_none() {
                    return Ok(false);
                }
                self.game_mode.overlap_tiles.insert((c.row * self.level.width + c.col) as usize);
                Ok(true)
            }
        }
    }

    /// RoguelikeDuelGameMode.ExtraStartCheck: the start button is enabled.
    fn duel_start_enabled(&self) -> bool {
        let g = &self.game_mode;
        let deployed = self.live_ops.iter().filter(|&&u| self.gm_is_character(u)).count();
        let want = if g.double { 2 } else { 1 };
        let chosen_ok = if g.chosen_enemies.is_empty() { deployed == 0 } else { g.chosen_enemies.len() == want && deployed <= g.chosen_enemies.len() };
        chosen_ok && g.sync && !g.confirmed && g.stage == DUEL_CHOSEN
    }

    /// Battle UI presses (`Snapshot.uiScript`), FIFO; a press waits until
    /// its button is enabled.
    pub(crate) fn game_mode_ui_input(&mut self) {
        while let Some(o) = self.game_mode.ui.first() {
            if o.tick > self.frame {
                return;
            }
            if o.action != "START_CONFIRM" {
                let o = self.game_mode.ui.remove(0);
                self.refuse(crate::backend::Mech::Component, format!("[STUB battle UI] action {} not hosted", o.action));
                continue;
            }
            match self.game_mode.mode {
                Mode::Duel => {
                    if !self.duel_start_enabled() {
                        return;
                    }
                    self.game_mode.ui.remove(0);
                    self.duel_confirm();
                }
                Mode::Deify => {
                    if self.game_mode.stage != 0 {
                        self.game_mode.ui.remove(0);
                        continue;
                    }
                    self.game_mode.ui.remove(0);
                    self.deify_confirm();
                }
                Mode::Default => {
                    self.game_mode.ui.remove(0);
                }
            }
        }
    }

    /// RoguelikeDuelGameMode.ReceiveUIBtnStartConfirm: confirmed; every card
    /// but the chosen operators' is hidden; every Character is withdrawn
    /// (still with the free-respawn card buff); the card buffs go.
    fn duel_confirm(&mut self) {
        self.game_mode.confirmed = true;
        let chosen: BTreeSet<usize> = self.game_mode.chosen_chars.iter().filter_map(|&u| self.world.op[u as usize].as_ref().map(|o| o.template as usize)).collect();
        for ti in 0..self.n_squad.min(self.cards.len()) {
            if !chosen.contains(&ti) {
                self.game_mode.hidden.insert(ti);
            }
        }
        let all: Vec<Uid> = self.live_ops.iter().copied().filter(|&u| self.gm_is_character(u)).collect();
        for u in all {
            self.withdraw_node(u, false, true, false);
        }
        self.game_mode.card_buffs = false;
        self.gm_log("start_confirm");
    }

    /// OnDuelBattleStart: KillAllEnemies (FinishWithNoReason on enemies and
    /// neutrals), stage BATTLE, SetCostIncreaseTime(1), _SummonChosenEnemies.
    fn duel_battle_start(&mut self) -> Result<(), String> {
        let chosen: Vec<(String, i32)> = self.game_mode.chosen_enemies.iter()
            .filter_map(|&u| self.world.enemy[u as usize].map(|e| (self.level.enemies[e.template as usize].key.clone(), World::cell_of(self.world.pos[u as usize]).col)))
            .collect();
        let all: Vec<Uid> = self.live_enemies.iter().chain(self.world.neutral_units.iter()).copied().filter(|&u| self.world.alive[u as usize]).collect();
        for u in all {
            self.world.enemy_marked_killed[u as usize] = true;
            self.finish_unit_code(u, None, "duel_clear", crate::world::finish::NONE);
        }
        self.game_mode.stage = DUEL_BATTLE;
        self.game_mode.choose_time = self.play_time;
        self.level.options.cost_increase_time = Fp::ONE;
        let want = if self.game_mode.double { 2 } else { 1 };
        if chosen.len() != want {
            return Err(format!("duel battle start with {} chosen enemies ({want} needed)", chosen.len()));
        }
        let picks: Vec<(&str, &String)> = if self.game_mode.double {
            let (a, b) = if chosen[1].1 < chosen[0].1 { (&chosen[1], &chosen[0]) } else { (&chosen[0], &chosen[1]) };
            vec![("Walk_1", &a.0), ("Walk_2", &b.0)]
        } else {
            vec![("Walk", &chosen[0].0)]
        };
        for (branch, key) in picks {
            let plan = crate::enemy_empty_animated::BranchSummon {
                buff: None, branch: branch.to_string(), index: BbRef::Lit(Some(0.0)), all: false,
                unharmful: false, managed: true, count_as_killed: false, set_host: false, enemy: Some(key.clone()),
            };
            let before = self.world.len();
            self.empty_animated_summon_branch(0, Some(0), &plan, None)?;
            for u in before..self.world.len() {
                if self.world.enemy[u].is_some() {
                    self.game_mode.summoned.push(u as Uid);
                }
            }
        }
        self.gm_log("battle_start");
        Ok(())
    }

    /// RoguelikeDeifyGameMode.ReceiveUIBtnStartConfirm -> ModifyCardsInStageBattle
    /// (RemoveCardBuff, every deify trap SwitchMode(1)); the UI plugin then
    /// runs SetChooseTime and InitDeifyStartBattleStage (stage BATTLE,
    /// SetCostIncreaseTime(1), the traps' battle mode).
    fn deify_confirm(&mut self) {
        self.game_mode.card_buffs = false;
        self.game_mode.choose_time = self.play_time;
        self.game_mode.stage = DEIFY_BATTLE;
        self.level.options.cost_increase_time = Fp::ONE;
        for t in self.game_mode.deify_traps.clone() {
            if self.world.alive[t as usize] {
                self.comp_switch_mode(t, 1, "deify_battle");
            }
        }
        self.gm_log("start_confirm");
    }

    /// Duel Tick -> _CheckGameFinish / Deify Tick -> CheckGameFinish, read
    /// by the late update after the ordinary game-over checks.
    pub(crate) fn game_mode_finish(&mut self) -> Option<Outcome> {
        if self.game_mode.finish.is_some() {
            return self.game_mode.finish;
        }
        let g = &self.game_mode;
        let remaining = g.max_time - self.play_time + g.choose_time;
        let out = match g.mode {
            Mode::Duel if g.stage == DUEL_BATTLE => {
                if remaining <= Fp::ZERO {
                    Some((2, Outcome::Win))
                } else if g.summoned.iter().all(|&u| !self.world.alive[u as usize])
                    && self.live_enemies.iter().all(|&u| !self.enemy_blocks_finish(u))
                    && self.world.neutral_units.iter().all(|&u| !self.world.alive[u as usize])
                    && self.pending_summons.is_empty()
                {
                    Some((3, Outcome::Win))
                } else {
                    None
                }
            }
            Mode::Deify if g.stage == DEIFY_BATTLE && remaining.floor_int() <= 0 => {
                let alive = g.chosen_chars.iter().any(|&u| self.world.alive[u as usize]);
                Some(if alive { (2, Outcome::Win) } else { (1, Outcome::Lose) })
            }
            _ => None,
        };
        let (result, o) = out?;
        self.game_mode.result = result;
        self.game_mode.finish = Some(o);
        self.gm_log(match result { 1 => "result_lose", 2 => "result_draw", _ => "result_win" });
        Some(o)
    }

    /// TryHookCheckWaveNotFinish: Duel `stage != CHOSEN || base`, Deify
    /// `stage == CHOSEN || base`.
    pub(crate) fn game_mode_wave_not_finish(&self, base: bool) -> bool {
        match self.game_mode.mode {
            Mode::Duel => self.game_mode.stage != DUEL_CHOSEN || base,
            Mode::Deify => self.game_mode.stage == 0 || base,
            Mode::Default => base,
        }
    }

    /// OnApplyingGlobalModifier: LIFE_POINT modifiers are cancelled in both
    /// modes (the duel's "失败不会扣除目标生命值").
    pub(crate) fn game_mode_cancels_life_point(&self) -> bool {
        self.game_mode.mode != Mode::Default
    }

    /// Duel OnEnemyFinished: in the battle stage an enemy reaching the exit
    /// loses the duel.
    pub(crate) fn game_mode_enemy_reached_exit(&mut self) {
        if self.game_mode.mode == Mode::Duel && self.game_mode.stage == DUEL_BATTLE && self.game_mode.finish.is_none() {
            self.game_mode.result = 1;
            self.game_mode.finish = Some(Outcome::Lose);
            self.gm_log("result_lose");
        }
    }

    /// PreProcessDeckCards / RemoveCardBuff: the choose-stage cost buff.
    pub(crate) fn game_mode_card_cost(&self, cost: i64) -> i64 {
        if self.game_mode.card_buffs { (cost - 999).max(0) } else { cost }
    }

    /// The choose-stage respawn buff (_SetRespawnTimeAndMultCntZero).
    pub(crate) fn game_mode_respawn_zero(&self) -> bool {
        self.game_mode.card_buffs
    }

    pub(crate) fn game_mode_card_hidden(&self, ti: usize) -> bool {
        self.game_mode.hidden.contains(&ti)
    }

    /// RoguelikeDuelGameMode.CheckBuildable: confirmed choose
    /// stage -> no; with chosen columns, within one column of the first;
    /// always within the placeable area.
    pub(crate) fn game_mode_buildable(&self, cell: crate::data::Cell) -> bool {
        let g = &self.game_mode;
        if g.mode != Mode::Duel {
            return true;
        }
        if g.stage == DUEL_CHOSEN {
            if g.confirmed {
                return false;
            }
            if let Some(&first) = g.chosen_cols.first() {
                if cell.col < first - 1 || first + 1 < cell.col {
                    return false;
                }
            }
        }
        g.area.is_none_or(|(b, e)| b <= cell.col && cell.col <= e)
    }

    /// CheckBuildable's Tile.GetCharacter + CanBuildOrOverlap (not read):
    /// [STUB] the duel walls -- the Traps tagged `duelwal`, the tag the
    /// mode's own opponent selector (trap_767_duelcdt JustSelector
    /// `_filterTag`) finds them by, whose mode makes their tile buildable --
    /// and the deify SetTilesEnableOverlap tiles take an operator on top.
    pub(crate) fn game_mode_overlappable(&self, occupant: Uid, idx: usize) -> bool {
        let m = &self.world.unit_meta[occupant as usize];
        if !m.is_trap() || !self.world.alive[occupant as usize] || self.game_mode.under.contains_key(&idx) {
            return false;
        }
        match self.game_mode.mode {
            Mode::Duel => m.filter_tags.iter().any(|t| t == "duelwal") && self.level.tiles[idx].buildable != 0,
            // The candle's Trap._buildCondition.overlapOptions
            // (_verifySourceProfessions 639: the eight operator
            // professions) take an operator in the choose stage; the
            // battle mode re-enables it by SetTilesEnableOverlap.
            Mode::Deify => self.game_mode.overlap_tiles.contains(&idx) || self.game_mode.deify_traps.contains(&occupant),
            Mode::Default => false,
        }
    }

    /// A squad operator was deployed (UnitManager register): Duel
    /// OnUnitRegistered (choose stage: its column is a chosen column, the
    /// chosen info needs a new sync); on top of a Trap, the Trap's buffs
    /// get ON_OWNER_OVERLAPPED with the operator as TARGET.
    pub(crate) fn game_mode_deployed(&mut self, uid: Uid, under: Option<Uid>) {
        let cell = self.gm_cell(uid);
        if self.game_mode.mode == Mode::Duel && self.game_mode.stage == DUEL_CHOSEN && self.gm_is_character(uid) {
            self.game_mode.chosen_cols.push(cell.col);
            self.game_mode.sync = false;
        }
        if let Some(t) = under {
            let idx = (cell.row * self.level.width + cell.col) as usize;
            self.game_mode.under.insert(idx, t);
            self.run_owner_event_target(t, crate::nodes::Ev::OwnerOverlapped, uid);
        }
    }

    /// The operator on top left: the Trap holds the tile again.
    pub(crate) fn game_mode_tile_vacated(&mut self, idx: usize) {
        if let Some(t) = self.game_mode.under.remove(&idx) {
            if self.world.alive[t as usize] && self.op_at_cell[idx].is_none() {
                self.op_at_cell[idx] = Some(t);
            }
        }
    }

    /// Duel OnCharacterFinished / Deify OnCharacterFinished
    /// , for a withdraw / dead-like withdraw / silent withdraw
    /// (reasons 4..6) of a Character in the choose stage.
    pub(crate) fn game_mode_character_finished(&mut self, uid: Uid, code: u8) {
        if self.game_mode.mode == Mode::Default || !(4..=6).contains(&code) {
            return;
        }
        let m = &self.world.unit_meta[uid as usize];
        if m.native_kind != "Character" || m.token_host.is_some() {
            return;
        }
        match self.game_mode.mode {
            Mode::Duel if self.game_mode.stage == DUEL_CHOSEN => {
                let col = self.gm_cell(uid).col;
                self.game_mode.chosen_chars.retain(|&u| u != uid);
                if let Some(i) = self.game_mode.chosen_cols.iter().position(|&c| c == col) {
                    self.game_mode.chosen_cols.remove(i);
                }
                if !self.game_mode.confirmed {
                    self.game_mode.chosen_enemies.clear();
                }
            }
            Mode::Deify if self.game_mode.stage == 0 => {
                self.game_mode.chosen_chars.retain(|&u| u != uid);
            }
            _ => {}
        }
    }

    /// One owner event with an explicit TARGET (Buff.OnOwnerOverlapped).
    fn run_owner_event_target(&mut self, owner: Uid, ev: crate::nodes::Ev, target: Uid) {
        let buffs: Vec<crate::buff::BuffUid> = self.buffs.by_owner[owner as usize].iter().copied()
            .filter(|&b| {
                let i = &self.buffs.insts[b as usize];
                !i.finished && i.enabled && self.buffs.specs[i.spec as usize].graph.as_ref().is_some_and(|g| g.ops(ev).is_some())
            })
            .collect();
        for b in buffs {
            if self.buffs.insts[b as usize].finished {
                continue;
            }
            let spec = self.buffs.insts[b as usize].spec as usize;
            let Some(g) = self.buffs.specs[spec].graph.clone() else { continue };
            let Some(ops) = g.ops(ev) else { continue };
            let mut cx = self.buff_ctx(b);
            cx.target = Some(target);
            self.run_buff_event_list(b, ev, &cx, ops);
        }
    }
}
