//! The battle simulation.
//!
//! [`Battle`] owns the complete dynamic state of one fight. It is advanced one
//! tick at a time with [`Battle::step`] and manipulated between ticks with
//! [`Command`]s through [`Battle::apply`].

mod effects;
mod step;
mod types;
mod view;

pub use types::*;
pub use view::*;

use crate::fp::Fp;
use crate::pack::content::model::{Deploy, Team};
use crate::pack::content::{ContentPack, Level};
use crate::pack::map::{build_route_with_smoother, Dir, RoutePath};
use crate::rng::{Fnv64, SubtractiveRng as Rng};
use crate::slots::{RulePolicies, RulesBox};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

/// Parameters that fully determine a battle together with its commands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleConfig {
    /// Level id.
    pub level: String,
    /// Unit ids of the squad.
    pub squad: Vec<String>,
    /// Seed of the battle's random number generator.
    pub seed: u64,
}

/// Why a battle could not be created or restored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BattleError {
    /// The level id is not in the pack.
    UnknownLevel(String),
    /// A squad unit id is not in the pack.
    UnknownUnit(String),
    /// A squad unit cannot be deployed by the player (summon-only).
    NotDeployable(String),
    /// A unit appears twice in the squad.
    DuplicateSquadUnit(String),
    /// The pack uses a custom effect or behavior without a registered handler.
    MissingHandler(String),
    /// The snapshot does not belong to this pack or is malformed.
    BadSnapshot(String),
}

impl fmt::Display for BattleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BattleError::UnknownLevel(s) => write!(f, "unknown level `{s}`"),
            BattleError::UnknownUnit(s) => write!(f, "unknown unit `{s}`"),
            BattleError::NotDeployable(s) => write!(f, "unit `{s}` cannot be in a squad"),
            BattleError::DuplicateSquadUnit(s) => {
                write!(f, "unit `{s}` appears twice in the squad")
            }
            BattleError::MissingHandler(s) => write!(f, "no handler registered for custom `{s}`"),
            BattleError::BadSnapshot(s) => write!(f, "bad snapshot: {s}"),
        }
    }
}

impl std::error::Error for BattleError {}

/// Arguments handed to a custom effect handler.
pub struct CustomCall<'a> {
    /// Entity that owns the effect.
    pub owner: u32,
    /// Entities chosen by the effect's selector.
    pub targets: &'a [u32],
    /// The effect's `params` value.
    pub params: &'a serde_json::Value,
}

/// Handler for `{"do": "custom"}` effects.
pub type EffectHandler = Arc<dyn Fn(&mut Battle, &CustomCall<'_>) + Send + Sync>;
/// Handler for a unit or enemy `behavior`, called once per tick per entity.
pub type BehaviorHandler = Arc<dyn Fn(&mut Battle, u32) + Send + Sync>;

/// Host-supplied code extensions. See `docs/EXTENDING.md`.
#[derive(Clone, Default)]
pub struct Registry {
    pub(crate) effects: BTreeMap<String, EffectHandler>,
    pub(crate) behaviors: BTreeMap<String, BehaviorHandler>,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Registry {
        Registry::default()
    }
    /// Registers a custom effect handler.
    pub fn effect(
        mut self,
        name: &str,
        f: impl Fn(&mut Battle, &CustomCall<'_>) + Send + Sync + 'static,
    ) -> Registry {
        self.effects.insert(name.to_string(), Arc::new(f));
        self
    }
    /// Registers a behavior handler.
    pub fn behavior(
        mut self,
        name: &str,
        f: impl Fn(&mut Battle, u32) + Send + Sync + 'static,
    ) -> Registry {
        self.behaviors.insert(name.to_string(), Arc::new(f));
        self
    }
}

/// Complete dynamic state; serialized into snapshots.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct State {
    pub tick: u32,
    pub cost: Fp,
    pub lives: u32,
    pub leaked_total: u32,
    pub outcome: Outcome,
    pub rng: Rng,
    pub next_id: u32,
    pub next_sched: usize,
    pub current_wave: u32,
    pub entities: Vec<Entity>,
    pub projectiles: Vec<Projectile>,
    pub squad: Vec<SquadSlot>,
    pub log: Vec<LoggedCommand>,
    pub event_hash: Fnv64,
    pub event_count: u64,
}

/// A serialized battle state. Content is referenced by id and must be supplied
/// again on restore; code handlers must be registered again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Pack id the snapshot was taken from.
    pub pack: String,
    /// Battle parameters.
    pub config: BattleConfig,
    /// Opaque state document.
    pub state: serde_json::Value,
}

/// One running battle executing on [`crate::engine::step_tick`] with pluggable
/// [`crate::slots::RulePolicies`] (defaulting to [`crate::slots::SimpleRules`]).
///
/// Wires 7 of the 8 [`crate::slots::RulePolicies`] slots directly into the pack
/// simulation (`phases`, `attack`, `block`, `sp`, `targeting`, `facing`,
/// `route_smoothing`). `SteeringPolicy` (free 2D kinematic velocity + wall
/// sliding) is intentionally unused here because pack enemies travel strictly
/// along 1D arc-length `RoutePath.progress` polylines with teleports,
/// progress-indexed waits, and `Effect::Displace` offsets.
#[derive(Clone)]
pub struct Battle {
    pub(crate) content: Arc<ContentPack>,
    pub(crate) level: usize,
    pub(crate) config: BattleConfig,
    pub(crate) s: State,
    pub(crate) events: Vec<EventRecord>,
    pub(crate) registry: Registry,
    pub(crate) rules: RulesBox,
    pub(crate) routes: Vec<RoutePath>,
    pub(crate) scratch: Vec<u8>,
    pub(crate) depth: u32,
}

impl Battle {
    /// Creates a battle without code extensions using [`crate::slots::SimpleRules`].
    pub fn new(content: Arc<ContentPack>, config: BattleConfig) -> Result<Battle, BattleError> {
        Battle::with_rules(content, config, Registry::new(), RulesBox::default())
    }

    /// Creates a battle with host-registered handlers using [`crate::slots::SimpleRules`].
    pub fn with_registry(
        content: Arc<ContentPack>,
        config: BattleConfig,
        registry: Registry,
    ) -> Result<Battle, BattleError> {
        Battle::with_rules(content, config, registry, RulesBox::default())
    }

    /// Creates a battle with host-registered handlers and a custom [`RulesBox`] policy bundle.
    pub fn with_rules(
        content: Arc<ContentPack>,
        config: BattleConfig,
        registry: Registry,
        rules: RulesBox,
    ) -> Result<Battle, BattleError> {
        let level = content
            .level_index(&config.level)
            .ok_or_else(|| BattleError::UnknownLevel(config.level.clone()))?;
        for n in content.custom_effect_names() {
            if !registry.effects.contains_key(n) {
                return Err(BattleError::MissingHandler(n.clone()));
            }
        }
        for n in content.custom_behavior_names() {
            if !registry.behaviors.contains_key(n) {
                return Err(BattleError::MissingHandler(n.clone()));
            }
        }
        let mut squad = Vec::new();
        for id in &config.squad {
            let u = content
                .unit_index(id)
                .ok_or_else(|| BattleError::UnknownUnit(id.clone()))?;
            if content.units[u].deploy == Deploy::Summon {
                return Err(BattleError::NotDeployable(id.clone()));
            }
            if squad.iter().any(|s: &SquadSlot| s.unit == u as u32) {
                return Err(BattleError::DuplicateSquadUnit(id.clone()));
            }
            squad.push(SquadSlot {
                unit: u as u32,
                cooldown: 0,
                entity: 0,
            });
        }
        let lvl = &content.levels[level];
        let tps = rules.phases().ticks_per_second().max(1) as i32;
        let walk = |x: i32, y: i32| lvl.walkable[(y * lvl.grid.w + x) as usize];
        let mut routes = Vec::with_capacity(lvl.route_ids.len());
        for rid in &lvl.route_ids {
            let rdef = &lvl.def.routes[rid];
            let built = build_route_with_smoother(
                &lvl.grid,
                &walk,
                &lvl.def.map.teleports,
                rdef,
                tps,
                rules.route_smoothing(),
            )
            .expect("validated route");
            routes.push(built);
        }
        let s = State {
            tick: 0,
            cost: lvl.def.start_cost,
            lives: lvl.def.life_points,
            leaked_total: 0,
            outcome: Outcome::Running,
            rng: Rng::from_u64(config.seed),
            next_id: 1,
            next_sched: 0,
            current_wave: 0,
            entities: Vec::new(),
            projectiles: Vec::new(),
            squad,
            log: Vec::new(),
            event_hash: Fnv64::new(),
            event_count: 0,
        };
        Ok(Battle {
            content,
            level,
            config,
            s,
            events: Vec::new(),
            registry,
            rules,
            routes,
            scratch: Vec::new(),
            depth: 0,
        })
    }

    /// Serializes the dynamic state.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            pack: self.content.manifest.id.clone(),
            config: self.config.clone(),
            state: serde_json::to_value(&self.s).expect("state serializes"),
        }
    }

    /// Rebuilds a battle from a snapshot using [`crate::slots::SimpleRules`].
    pub fn restore(
        content: Arc<ContentPack>,
        snapshot: &Snapshot,
        registry: Registry,
    ) -> Result<Battle, BattleError> {
        Battle::restore_with_rules(content, snapshot, registry, RulesBox::default())
    }

    /// Rebuilds a battle from a snapshot with a custom [`RulesBox`] policy bundle.
    pub fn restore_with_rules(
        content: Arc<ContentPack>,
        snapshot: &Snapshot,
        registry: Registry,
        rules: RulesBox,
    ) -> Result<Battle, BattleError> {
        if snapshot.pack != content.manifest.id {
            return Err(BattleError::BadSnapshot(format!(
                "snapshot is for pack `{}`, got `{}`",
                snapshot.pack, content.manifest.id
            )));
        }
        let mut b = Battle::with_rules(content, snapshot.config.clone(), registry, rules)?;
        b.s = serde_json::from_value(snapshot.state.clone())
            .map_err(|e| BattleError::BadSnapshot(e.to_string()))?;
        Ok(b)
    }

    /// Active rule policy bundle driving this battle's mechanism slots.
    pub fn rules(&self) -> &RulesBox {
        &self.rules
    }
    /// Policy-smoothed route geometry for this battle's level.
    pub fn routes(&self) -> &[RoutePath] {
        &self.routes
    }
    pub(crate) fn tps(&self) -> i32 {
        self.rules.phases().ticks_per_second().max(1) as i32
    }
    pub(crate) fn dt(&self) -> Fp {
        self.rules.phases().fixed_delta()
    }
    pub(crate) fn secs_to_ticks(&self, s: Fp) -> u32 {
        (s.mul(Fp::from_int(self.tps() as i64)).round_int() as i32).max(0) as u32
    }

    /// The content pack in use.
    pub fn content(&self) -> &Arc<ContentPack> {
        &self.content
    }
    /// The level being played.
    pub fn level(&self) -> &Level {
        &self.content.levels[self.level]
    }
    /// The parameters the battle was created with.
    pub fn config(&self) -> &BattleConfig {
        &self.config
    }
    /// Ticks simulated so far.
    pub fn tick(&self) -> u32 {
        self.s.tick
    }
    /// Current result.
    pub fn outcome(&self) -> Outcome {
        self.s.outcome
    }
    /// Current deployment cost.
    pub fn cost(&self) -> Fp {
        self.s.cost
    }
    /// Remaining lives.
    pub fn lives(&self) -> u32 {
        self.s.lives
    }
    /// Commands applied so far, with their ticks.
    pub fn command_log(&self) -> &[LoggedCommand] {
        &self.s.log
    }
    /// Hash over every event emitted since the battle started.
    pub fn event_hash(&self) -> u64 {
        self.s.event_hash.finish()
    }
    /// Number of events emitted since the battle started.
    pub fn event_count(&self) -> u64 {
        self.s.event_count
    }
    /// Hash of the complete dynamic state.
    pub fn state_hash(&self) -> u64 {
        let bytes = serde_json::to_vec(&self.s).expect("state serializes");
        crate::rng::fnv64(&bytes)
    }
    /// Drains the events produced since the last call.
    pub fn take_events(&mut self) -> Vec<EventRecord> {
        std::mem::take(&mut self.events)
    }
    /// Looks up a living or just-killed entity by id.
    pub fn entity(&self, id: u32) -> Option<&Entity> {
        self.idx_of(id).map(|i| &self.s.entities[i])
    }
    /// All entities in id order.
    pub fn entities(&self) -> &[Entity] {
        &self.s.entities
    }
    /// Squad slots.
    pub fn squad(&self) -> &[SquadSlot] {
        &self.s.squad
    }
    /// The battle's random number generator, for custom handlers.
    pub fn rng(&mut self) -> &mut Rng {
        &mut self.s.rng
    }

    pub(crate) fn idx_of(&self, id: u32) -> Option<usize> {
        self.s.entities.binary_search_by_key(&id, |e| e.id).ok()
    }

    pub(crate) fn emit(&mut self, event: Event) {
        let rec = EventRecord {
            tick: self.s.tick,
            event,
        };
        self.scratch.clear();
        serde_json::to_writer(&mut self.scratch, &rec).expect("event serializes");
        self.s.event_hash.write(&self.scratch);
        self.s.event_count += 1;
        self.events.push(rec);
    }

    /// Unit entity standing on a tile.
    pub fn unit_at(&self, x: i32, y: i32) -> Option<&Entity> {
        self.s
            .entities
            .iter()
            .find(|e| e.alive && e.team == Team::Player && e.tile == (x, y))
    }

    /// Whether `unit` (a definition id) could be deployed on `(x, y)` ignoring
    /// cost and cool-down.
    pub fn tile_accepts(&self, unit: usize, x: i32, y: i32) -> bool {
        let lvl = self.level();
        match lvl.grid.get(x, y) {
            Some(t) => {
                self.content.units[unit]
                    .deploy
                    .fits(self.content.tiles[t as usize].deploy)
                    && self.unit_at(x, y).is_none()
            }
            None => false,
        }
    }

    /// All tiles where the squad unit with this id can be deployed right now,
    /// ignoring cost and cool-down. Empty for unknown units.
    pub fn deployable_tiles(&self, unit_id: &str) -> Vec<[i32; 2]> {
        let Some(u) = self.content.unit_index(unit_id) else {
            return Vec::new();
        };
        let g = &self.level().grid;
        let mut v = Vec::new();
        for y in 0..g.h {
            for x in 0..g.w {
                if self.tile_accepts(u, x, y) {
                    v.push([x, y]);
                }
            }
        }
        v
    }

    /// Checks a command against the current state without applying it.
    pub fn check(&self, cmd: &Command) -> Result<(), Reject> {
        if self.s.outcome != Outcome::Running {
            return Err(Reject::BattleOver);
        }
        match cmd {
            Command::Deploy { unit, at, .. } => {
                let u = self.content.unit_index(unit).ok_or(Reject::UnknownUnit)? as u32;
                let slot = self
                    .s
                    .squad
                    .iter()
                    .find(|s| s.unit == u)
                    .ok_or(Reject::NotInSquad)?;
                if slot.entity != 0 {
                    return Err(Reject::AlreadyDeployed);
                }
                if slot.cooldown > 0 {
                    return Err(Reject::OnCooldown {
                        ticks: slot.cooldown,
                    });
                }
                let def = &self.content.units[u as usize];
                if self.s.cost < Fp::from_int(def.cost as i64) {
                    return Err(Reject::NotEnoughCost);
                }
                let lvl = self.level();
                let t = lvl.grid.get(at[0], at[1]).ok_or(Reject::OutOfBounds)?;
                if !def.deploy.fits(self.content.tiles[t as usize].deploy) {
                    return Err(Reject::TileNotDeployable);
                }
                if self.unit_at(at[0], at[1]).is_some() {
                    return Err(Reject::TileOccupied);
                }
                if let Some(limit) = lvl.def.deploy_limit {
                    let n = self.s.squad.iter().filter(|s| s.entity != 0).count() as u32;
                    if n >= limit {
                        return Err(Reject::DeployLimitReached);
                    }
                }
                Ok(())
            }
            Command::Retreat { at } => match self.unit_at(at[0], at[1]) {
                Some(e) if self.s.squad.iter().any(|s| s.entity == e.id) => Ok(()),
                _ => Err(Reject::NoUnitThere),
            },
            Command::Skill { at, slot } => {
                let e = self.unit_at(at[0], at[1]).ok_or(Reject::NoUnitThere)?;
                let st = e.skills.get(*slot).ok_or(Reject::NoSuchSkill)?;
                let sk = &self.content.skills[st.skill as usize];
                if sk.trigger != crate::pack::content::model::Trigger::Manual {
                    return Err(Reject::SkillNotManual);
                }
                if st.active_left > 0 {
                    return Err(Reject::SkillActive);
                }
                if st.sp < sk.sp.cost {
                    return Err(Reject::SkillNotReady);
                }
                let ix = self.idx_of(e.id).expect("entity exists");
                if self.has_flag(ix, crate::pack::content::model::Flag::Silence)
                    || self.has_flag(ix, crate::pack::content::model::Flag::Stun)
                {
                    return Err(Reject::Silenced);
                }
                if sk.needs_target && self.attack_candidates(ix).is_empty() {
                    return Err(Reject::NoTarget);
                }
                Ok(())
            }
        }
    }

    /// Validates and applies a command. A rejected command changes nothing and
    /// is not recorded in the command log.
    pub fn apply(&mut self, cmd: Command) -> Result<(), Reject> {
        self.check(&cmd)?;
        match &cmd {
            Command::Deploy { unit, at, dir } => {
                let u = self.content.unit_index(unit).expect("checked") as u32;
                self.deploy_unit(u, (at[0], at[1]), *dir);
            }
            Command::Retreat { at } => {
                let id = self.unit_at(at[0], at[1]).expect("checked").id;
                self.retreat_unit(id);
            }
            Command::Skill { at, slot } => {
                let id = self.unit_at(at[0], at[1]).expect("checked").id;
                let ix = self.idx_of(id).expect("exists");
                self.start_skill(ix, *slot);
            }
        }
        self.s.log.push(LoggedCommand {
            tick: self.s.tick,
            command: cmd,
        });
        Ok(())
    }

    fn deploy_unit(&mut self, unit: u32, tile: (i32, i32), dir: Dir) {
        let c = self.content.clone();
        let def = &c.units[unit as usize];
        self.s.cost -= Fp::from_int(def.cost as i64);
        let id = self.alloc_id();
        let e = self.make_unit(id, unit, tile, dir);
        self.s.entities.push(e);
        if let Some(slot) = self.s.squad.iter_mut().find(|s| s.unit == unit) {
            slot.entity = id;
        }
        self.emit(Event::Deployed {
            id,
            def: unit,
            at: [tile.0, tile.1],
            dir,
        });
        self.apply_passives(id);
    }

    pub(crate) fn alloc_id(&mut self) -> u32 {
        let id = self.s.next_id;
        self.s.next_id += 1;
        id
    }

    pub(crate) fn make_unit(&self, id: u32, unit: u32, tile: (i32, i32), dir: Dir) -> Entity {
        let def = &self.content.units[unit as usize];
        Entity {
            id,
            team: Team::Player,
            def: unit,
            pos: (Fp::from_int(tile.0 as i64), Fp::from_int(tile.1 as i64)),
            tile,
            dir,
            hp: def.stats.hp,
            shield: Fp::ZERO,
            buffs: Vec::new(),
            atk_cd: 0,
            skills: self.initial_skills(&def.skills),
            alive: true,
            leaked: false,
            killer: 0,
            route: 0,
            progress: Fp::ZERO,
            wait_idx: 0,
            wait_left: 0,
            blocked_by: 0,
            life_left: if def.lifetime > Fp::ZERO {
                self.secs_to_ticks(def.lifetime) as i32
            } else {
                -1
            },
        }
    }

    pub(crate) fn initial_skills(&self, ids: &[String]) -> Vec<SkillState> {
        ids.iter()
            .map(|sid| {
                let si = self.content.skill_index(sid).expect("validated");
                SkillState {
                    skill: si as u32,
                    sp: self.content.skills[si].sp.initial,
                    active_left: 0,
                }
            })
            .collect()
    }

    fn retreat_unit(&mut self, id: u32) {
        let c = self.content.clone();
        let ix = self.idx_of(id).expect("exists");
        let unit = self.s.entities[ix].def;
        let def = &c.units[unit as usize];
        let refund = Fp::from_int(def.cost as i64).mul(def.retreat_refund).floor_int();
        self.s.cost = (self.s.cost + Fp::from_int(refund)).min(self.level().def.max_cost);
        self.release_blocked(id);
        self.s.entities.remove(ix);
        self.free_squad_slot(id, def.redeploy);
        self.emit(Event::Retreated { id });
    }

    pub(crate) fn free_squad_slot(&mut self, entity: u32, redeploy: Fp) {
        let cd = self.secs_to_ticks(redeploy);
        if let Some(slot) = self.s.squad.iter_mut().find(|s| s.entity == entity) {
            slot.entity = 0;
            slot.cooldown = cd;
        }
    }

    pub(crate) fn release_blocked(&mut self, unit: u32) {
        for e in self.s.entities.iter_mut() {
            if e.blocked_by == unit {
                e.blocked_by = 0;
            }
        }
    }
}

#[cfg(test)]
mod slot_wiring_tests {
    use super::*;
    use crate::data::{Cell, Direction};
    use crate::pack::replay::{self, Replay};
    use crate::slots::{
        AttackTiming, AttackTimingPolicy, BlockCandidate, BlockPolicy, FacingPolicy, PhasePolicy,
        RouteSmoothingPolicy, RulePolicies, RulesBox, SimpleAttackTiming, SimpleBlockPolicy,
        SimpleFacingPolicy, SimplePhasePolicy, SimpleRouteSmoother, SimpleRules, SimpleSpPolicy,
        SimpleSteeringPolicy, SimpleTargetingPolicy, SpChargePolicy, SpTrigger, TargetCandidate,
        TargetingPolicy,
    };
    use crate::steering::V2;
    use std::cmp::Ordering;
    use std::collections::BTreeMap;

    fn test_pack() -> Arc<ContentPack> {
        let mut files = BTreeMap::new();
        files.insert(
            "pack.json".into(),
            r#"{"id":"slot-test","name":"Slot Test","version":"0.1.0","format":1}"#.into(),
        );
        files.insert(
            "tiles.json".into(),
            r##"[
              {"id":"road","glyph":".","walkable":true,"deploy":"ground"},
              {"id":"high","glyph":"^","walkable":false,"deploy":"high"},
              {"id":"wall","glyph":"#","walkable":false,"deploy":"none"},
              {"id":"spawn","glyph":"S","walkable":true,"deploy":"none"},
              {"id":"goal","glyph":"G","walkable":true,"deploy":"none"}
            ]"##
            .into(),
        );
        files.insert(
            "buffs.json".into(),
            r#"[
              {"id":"fury","duration":4.0,"mods":[{"stat":"atk","op":"scale","value":0.6}]}
            ]"#
            .into(),
        );
        files.insert(
            "skills.json".into(),
            r#"[
              {"id":"surge","name":"Surge","trigger":"auto","duration":4.0,
               "sp":{"gain":"time","cost":6,"initial":0,"rate":1.5},
               "effects":[{"do":"buff","id":"fury","to":"self"}]},
              {"id":"strike","name":"Strike","trigger":"auto","needs_target":true,
               "sp":{"gain":"attack","cost":3,"initial":0,"rate":1.0},
               "effects":[{"do":"damage","amount":{"atk":2.2},"kind":"physical","to":"target"}]}
            ]"#
            .into(),
        );
        files.insert(
            "units.json".into(),
            r#"[
              {"id":"guard","name":"Guard","class":"guard","glyph":"G","deploy":"ground",
               "cost":10,"redeploy":15,"block":2,
               "stats":{"hp":1400,"atk":180,"def":120,"res":0},
               "attack_interval":1.2,"range":{"tiles":[[0,0],[1,0],[-1,0]]},
               "attack":{"kind":"physical","count":1},
               "skills":["surge"]},
              {"id":"archer","name":"Archer","class":"sniper","glyph":"A","deploy":"high",
               "cost":10,"redeploy":15,"block":0,
               "stats":{"hp":700,"atk":150,"def":40,"res":0},
               "attack_interval":1.0,"range":{"rect":{"front":4,"back":1,"half_width":2}},
               "attack":{"kind":"physical","count":1,"hits_air":true},
               "skills":["strike"]},
              {"id":"medic","name":"Medic","class":"medic","glyph":"M","deploy":"high",
               "cost":10,"redeploy":15,"block":0,
               "stats":{"hp":700,"atk":140,"def":30,"res":0},
               "attack_interval":1.6,"range":{"rect":{"front":3,"back":1,"half_width":2}},
               "attack":{"kind":"heal","count":1}}
            ]"#
            .into(),
        );
        files.insert(
            "enemies.json".into(),
            r#"[
              {"id":"runner","name":"Runner","glyph":"r","move":"ground",
               "stats":{"hp":520,"atk":130,"def":20,"res":0},
               "speed":1.0,"attack_interval":1.3,"leak_cost":1,
               "attack":{"kind":"physical"}},
              {"id":"bruiser","name":"Bruiser","glyph":"B","move":"ground",
               "stats":{"hp":1350,"atk":210,"def":90,"res":0},
               "speed":0.6,"attack_interval":1.8,"leak_cost":2,
               "attack":{"kind":"physical"}}
            ]"#
            .into(),
        );
        files.insert(
            "levels/corner.json".into(),
            r####"{
              "id":"corner","name":"Corner","life_points":5,"start_cost":40,"max_cost":99,"cost_regen":1.0,
              "suggested_squad":["guard","archer","medic"],
              "map":{
                "legend":{"#":"wall",".":"road","^":"high","S":"spawn","G":"goal"},
                "rows":[
                  "##^^##",
                  "S....#",
                  "#....#",
                  "###..G"
                ]
              },
              "routes":{
                "main":{"move":"ground","points":[{"at":[0,1]},{"at":[5,3]}]}
              },
              "waves":[
                {"delay":0.5,"fragments":[
                  {"delay":0.0,"actions":[
                    {"enemy":"bruiser","route":"main","count":2,"delay":0.0,"interval":2.0},
                    {"enemy":"runner","route":"main","count":4,"delay":0.8,"interval":1.3}
                  ]}
                ]}
              ]
            }"####
            .into(),
        );
        Arc::new(ContentPack::from_files(&files).expect("valid test pack"))
    }

    fn test_replay() -> Replay {
        Replay {
            format: 1,
            pack: "slot-test".into(),
            level: "corner".into(),
            squad: vec!["guard".into(), "archer".into(), "medic".into()],
            seed: 7,
            commands: vec![
                LoggedCommand {
                    tick: 1,
                    command: Command::Deploy {
                        unit: "guard".into(),
                        at: [4, 3],
                        dir: Dir::Left,
                    },
                },
                LoggedCommand {
                    tick: 2,
                    command: Command::Deploy {
                        unit: "archer".into(),
                        at: [2, 0],
                        dir: Dir::Down,
                    },
                },
                LoggedCommand {
                    tick: 3,
                    command: Command::Deploy {
                        unit: "medic".into(),
                        at: [3, 0],
                        dir: Dir::Down,
                    },
                },
            ],
            result: None,
        }
    }

    const SIMPLE_STEER: SimpleSteeringPolicy = SimpleSteeringPolicy {
        params: crate::steering::SteeringParams {
            responsiveness: 6.0,
            max_accel: 10.0,
            avoid_margin: 0.25,
            avoid_weight: 1.5,
        },
    };

    // ---- custom swap policies (one per wired slot) -------------------------

    struct SlowAttack;
    impl AttackTimingPolicy for SlowAttack {
        fn compute_timing(&self, base_interval: Fp, attack_speed: Fp, dt: Fp) -> AttackTiming {
            let mut t = SimpleAttackTiming.compute_timing(base_interval, attack_speed, dt);
            t.interval = t.interval.mul(Fp::from_int(2));
            t
        }
    }
    struct SlowAttackRules;
    impl RulePolicies for SlowAttackRules {
        type Phases = SimplePhasePolicy;
        type Attack = SlowAttack;
        type Block = SimpleBlockPolicy;
        type Sp = SimpleSpPolicy;
        type Targeting = SimpleTargetingPolicy;
        type Steering = SimpleSteeringPolicy;
        type Facing = SimpleFacingPolicy;
        type RouteSmoothing = SimpleRouteSmoother;
        fn phases(&self) -> &Self::Phases { &SimplePhasePolicy }
        fn attack(&self) -> &Self::Attack { &SlowAttack }
        fn block(&self) -> &Self::Block { &SimpleBlockPolicy }
        fn sp(&self) -> &Self::Sp { &SimpleSpPolicy }
        fn targeting(&self) -> &Self::Targeting { &SimpleTargetingPolicy }
        fn steering(&self) -> &Self::Steering { &SIMPLE_STEER }
        fn facing(&self) -> &Self::Facing { &SimpleFacingPolicy }
        fn route_smoothing(&self) -> &Self::RouteSmoothing { &SimpleRouteSmoother }
    }

    struct FastSp;
    impl SpChargePolicy for FastSp {
        fn sp_delta(&self, trigger: SpTrigger, base_rate: Fp, rate_multiplier: Fp, dt: Fp) -> Fp {
            SimpleSpPolicy
                .sp_delta(trigger, base_rate, rate_multiplier, dt)
                .mul(Fp::from_int(3))
        }
    }
    struct FastSpRules;
    impl RulePolicies for FastSpRules {
        type Phases = SimplePhasePolicy;
        type Attack = SimpleAttackTiming;
        type Block = SimpleBlockPolicy;
        type Sp = FastSp;
        type Targeting = SimpleTargetingPolicy;
        type Steering = SimpleSteeringPolicy;
        type Facing = SimpleFacingPolicy;
        type RouteSmoothing = SimpleRouteSmoother;
        fn phases(&self) -> &Self::Phases { &SimplePhasePolicy }
        fn attack(&self) -> &Self::Attack { &SimpleAttackTiming }
        fn block(&self) -> &Self::Block { &SimpleBlockPolicy }
        fn sp(&self) -> &Self::Sp { &FastSp }
        fn targeting(&self) -> &Self::Targeting { &SimpleTargetingPolicy }
        fn steering(&self) -> &Self::Steering { &SIMPLE_STEER }
        fn facing(&self) -> &Self::Facing { &SimpleFacingPolicy }
        fn route_smoothing(&self) -> &Self::RouteSmoothing { &SimpleRouteSmoother }
    }

    struct ReverseTargeting;
    impl TargetingPolicy for ReverseTargeting {
        fn compare_attack(&self, a: &TargetCandidate, b: &TargetCandidate, _pf: bool) -> Ordering {
            b.dist_to_goal.cmp(&a.dist_to_goal).then_with(|| b.uid.cmp(&a.uid))
        }
        fn compare_heal(&self, a: &TargetCandidate, b: &TargetCandidate) -> Ordering {
            b.hp_ratio.cmp(&a.hp_ratio).then_with(|| b.uid.cmp(&a.uid))
        }
    }
    struct ReverseTargetRules;
    impl RulePolicies for ReverseTargetRules {
        type Phases = SimplePhasePolicy;
        type Attack = SimpleAttackTiming;
        type Block = SimpleBlockPolicy;
        type Sp = SimpleSpPolicy;
        type Targeting = ReverseTargeting;
        type Steering = SimpleSteeringPolicy;
        type Facing = SimpleFacingPolicy;
        type RouteSmoothing = SimpleRouteSmoother;
        fn phases(&self) -> &Self::Phases { &SimplePhasePolicy }
        fn attack(&self) -> &Self::Attack { &SimpleAttackTiming }
        fn block(&self) -> &Self::Block { &SimpleBlockPolicy }
        fn sp(&self) -> &Self::Sp { &SimpleSpPolicy }
        fn targeting(&self) -> &Self::Targeting { &ReverseTargeting }
        fn steering(&self) -> &Self::Steering { &SIMPLE_STEER }
        fn facing(&self) -> &Self::Facing { &SimpleFacingPolicy }
        fn route_smoothing(&self) -> &Self::RouteSmoothing { &SimpleRouteSmoother }
    }

    struct NoBlock;
    impl BlockPolicy for NoBlock {
        fn intercept_radius_sq(&self) -> Fp {
            Fp::ZERO
        }
        fn can_block(&self, _candidate: &BlockCandidate, _free_capacity: i64) -> bool {
            false
        }
        fn blocked_offset(&self, _s: V2, target: V2, _d: f32, _st: &[V2]) -> V2 {
            target
        }
    }
    struct NoBlockRules;
    impl RulePolicies for NoBlockRules {
        type Phases = SimplePhasePolicy;
        type Attack = SimpleAttackTiming;
        type Block = NoBlock;
        type Sp = SimpleSpPolicy;
        type Targeting = SimpleTargetingPolicy;
        type Steering = SimpleSteeringPolicy;
        type Facing = SimpleFacingPolicy;
        type RouteSmoothing = SimpleRouteSmoother;
        fn phases(&self) -> &Self::Phases { &SimplePhasePolicy }
        fn attack(&self) -> &Self::Attack { &SimpleAttackTiming }
        fn block(&self) -> &Self::Block { &NoBlock }
        fn sp(&self) -> &Self::Sp { &SimpleSpPolicy }
        fn targeting(&self) -> &Self::Targeting { &SimpleTargetingPolicy }
        fn steering(&self) -> &Self::Steering { &SIMPLE_STEER }
        fn facing(&self) -> &Self::Facing { &SimpleFacingPolicy }
        fn route_smoothing(&self) -> &Self::RouteSmoothing { &SimpleRouteSmoother }
    }

    struct AlwaysUpFacing;
    impl FacingPolicy for AlwaysUpFacing {
        fn should_turn(&self, _dx: f32, _dy: f32) -> bool {
            true
        }
        fn quantize_direction(&self, _dx: f32, _dy: f32) -> Option<Direction> {
            Some(Direction::Up)
        }
    }
    struct AlwaysUpFacingRules;
    impl RulePolicies for AlwaysUpFacingRules {
        type Phases = SimplePhasePolicy;
        type Attack = SimpleAttackTiming;
        type Block = SimpleBlockPolicy;
        type Sp = SimpleSpPolicy;
        type Targeting = SimpleTargetingPolicy;
        type Steering = SimpleSteeringPolicy;
        type Facing = AlwaysUpFacing;
        type RouteSmoothing = SimpleRouteSmoother;
        fn phases(&self) -> &Self::Phases { &SimplePhasePolicy }
        fn attack(&self) -> &Self::Attack { &SimpleAttackTiming }
        fn block(&self) -> &Self::Block { &SimpleBlockPolicy }
        fn sp(&self) -> &Self::Sp { &SimpleSpPolicy }
        fn targeting(&self) -> &Self::Targeting { &SimpleTargetingPolicy }
        fn steering(&self) -> &Self::Steering { &SIMPLE_STEER }
        fn facing(&self) -> &Self::Facing { &AlwaysUpFacing }
        fn route_smoothing(&self) -> &Self::RouteSmoothing { &SimpleRouteSmoother }
    }

    struct NoOpSmoother;
    impl RouteSmoothingPolicy for NoOpSmoother {
        fn smooth_waypoints(&self, waypoints: &[V2], _passable: &dyn Fn(Cell) -> bool) -> Vec<V2> {
            waypoints.to_vec()
        }
    }
    struct UnsmoothedRouteRules;
    impl RulePolicies for UnsmoothedRouteRules {
        type Phases = SimplePhasePolicy;
        type Attack = SimpleAttackTiming;
        type Block = SimpleBlockPolicy;
        type Sp = SimpleSpPolicy;
        type Targeting = SimpleTargetingPolicy;
        type Steering = SimpleSteeringPolicy;
        type Facing = SimpleFacingPolicy;
        type RouteSmoothing = NoOpSmoother;
        fn phases(&self) -> &Self::Phases { &SimplePhasePolicy }
        fn attack(&self) -> &Self::Attack { &SimpleAttackTiming }
        fn block(&self) -> &Self::Block { &SimpleBlockPolicy }
        fn sp(&self) -> &Self::Sp { &SimpleSpPolicy }
        fn targeting(&self) -> &Self::Targeting { &SimpleTargetingPolicy }
        fn steering(&self) -> &Self::Steering { &SIMPLE_STEER }
        fn facing(&self) -> &Self::Facing { &SimpleFacingPolicy }
        fn route_smoothing(&self) -> &Self::RouteSmoothing { &NoOpSmoother }
    }

    struct FastTickPhases;
    impl PhasePolicy for FastTickPhases {
        fn ticks_per_second(&self) -> u32 {
            20
        }
        fn post_fsm_buff_order(&self) -> bool {
            true
        }
    }
    struct FastTickPhaseRules;
    impl RulePolicies for FastTickPhaseRules {
        type Phases = FastTickPhases;
        type Attack = SimpleAttackTiming;
        type Block = SimpleBlockPolicy;
        type Sp = SimpleSpPolicy;
        type Targeting = SimpleTargetingPolicy;
        type Steering = SimpleSteeringPolicy;
        type Facing = SimpleFacingPolicy;
        type RouteSmoothing = SimpleRouteSmoother;
        fn phases(&self) -> &Self::Phases { &FastTickPhases }
        fn attack(&self) -> &Self::Attack { &SimpleAttackTiming }
        fn block(&self) -> &Self::Block { &SimpleBlockPolicy }
        fn sp(&self) -> &Self::Sp { &SimpleSpPolicy }
        fn targeting(&self) -> &Self::Targeting { &SimpleTargetingPolicy }
        fn steering(&self) -> &Self::Steering { &SIMPLE_STEER }
        fn facing(&self) -> &Self::Facing { &SimpleFacingPolicy }
        fn route_smoothing(&self) -> &Self::RouteSmoothing { &SimpleRouteSmoother }
    }

    #[test]
    fn swapping_each_wired_slot_changes_outcome_or_hash_and_restores_on_default() {
        let pack = test_pack();
        let rp = test_replay();

        let base_battle = replay::run_with_rules(
            pack.clone(),
            &rp,
            Registry::new(),
            RulesBox::new(SimpleRules::default()),
            replay::DEFAULT_MAX_TICKS,
        )
        .expect("baseline replay runs");
        let base_res = replay::result_of(&base_battle);
        let base_route_len = base_battle.routes()[0].total;
        assert_eq!(base_res.outcome, Outcome::Won, "baseline should clear");

        // 1. AttackTimingPolicy swap (2x attack interval) -> hash & ticks change.
        let slow_atk = replay::run_with_rules(
            pack.clone(),
            &rp,
            Registry::new(),
            RulesBox::new(SlowAttackRules),
            replay::DEFAULT_MAX_TICKS,
        )
        .expect("slow attack run");
        let slow_res = replay::result_of(&slow_atk);
        assert_ne!(slow_res.event_hash, base_res.event_hash, "AttackTimingPolicy swap must change event hash");
        assert_ne!(slow_res.ticks, base_res.ticks, "AttackTimingPolicy swap must change battle duration");

        // 2. SpChargePolicy swap (3x SP gain) -> hash changes.
        let fast_sp = replay::run_with_rules(
            pack.clone(),
            &rp,
            Registry::new(),
            RulesBox::new(FastSpRules),
            replay::DEFAULT_MAX_TICKS,
        )
        .expect("fast sp run");
        let fast_sp_res = replay::result_of(&fast_sp);
        assert_ne!(fast_sp_res.event_hash, base_res.event_hash, "SpChargePolicy swap must change event hash");

        // 3. TargetingPolicy swap (reverse goal distance) -> hash changes.
        let rev_tgt = replay::run_with_rules(
            pack.clone(),
            &rp,
            Registry::new(),
            RulesBox::new(ReverseTargetRules),
            replay::DEFAULT_MAX_TICKS,
        )
        .expect("reverse target run");
        let rev_tgt_res = replay::result_of(&rev_tgt);
        assert_ne!(rev_tgt_res.event_hash, base_res.event_hash, "TargetingPolicy swap must change event hash");

        // 4. BlockPolicy swap (no blocking) -> hash changes and no Blocked events occur.
        let no_blk = replay::run_with_rules(
            pack.clone(),
            &rp,
            Registry::new(),
            RulesBox::new(NoBlockRules),
            replay::DEFAULT_MAX_TICKS,
        )
        .expect("no block run");
        let no_blk_res = replay::result_of(&no_blk);
        assert_ne!(no_blk_res.event_hash, base_res.event_hash, "BlockPolicy swap must change event hash");
        assert!(
            !no_blk.events.iter().any(|ev| matches!(ev.event, Event::Blocked { .. })),
            "NoBlock policy must prevent all Blocked events"
        );

        // 5. RouteSmoothingPolicy swap (unsmoothed Manhattan) -> route is strictly longer & hash changes.
        let unsmoothed = replay::run_with_rules(
            pack.clone(),
            &rp,
            Registry::new(),
            RulesBox::new(UnsmoothedRouteRules),
            replay::DEFAULT_MAX_TICKS,
        )
        .expect("unsmoothed route run");
        assert!(
            unsmoothed.routes()[0].total > base_route_len,
            "SimpleRouteSmoother must shortcut corner (smoothed={} vs raw={})",
            base_route_len,
            unsmoothed.routes()[0].total
        );
        let unsmoothed_res = replay::result_of(&unsmoothed);
        assert_ne!(unsmoothed_res.event_hash, base_res.event_hash, "RouteSmoothingPolicy swap must change event hash");

        // 6. PhasePolicy swap (20 tps + post-FSM buff order) -> hash changes.
        let alt_phase = replay::run_with_rules(
            pack.clone(),
            &rp,
            Registry::new(),
            RulesBox::new(FastTickPhaseRules),
            replay::DEFAULT_MAX_TICKS,
        )
        .expect("alt phase run");
        let alt_phase_res = replay::result_of(&alt_phase);
        assert_ne!(alt_phase_res.event_hash, base_res.event_hash, "PhasePolicy swap must change event hash");

        // 7. FacingPolicy swap -> mid-battle hostile facing and state hash diverge.
        let mut b_default_face = Battle::with_rules(
            pack.clone(),
            BattleConfig { level: rp.level.clone(), squad: rp.squad.clone(), seed: rp.seed },
            Registry::new(),
            RulesBox::new(SimpleRules::default()),
        )
        .unwrap();
        let mut b_up_face = Battle::with_rules(
            pack.clone(),
            BattleConfig { level: rp.level.clone(), squad: rp.squad.clone(), seed: rp.seed },
            Registry::new(),
            RulesBox::new(AlwaysUpFacingRules),
        )
        .unwrap();
        b_default_face.run_ticks(60);
        b_up_face.run_ticks(60);
        let host_def = b_default_face
            .entities()
            .iter()
            .find(|e| e.team == Team::Hostile)
            .expect("hostile spawned");
        let host_up = b_up_face
            .entities()
            .iter()
            .find(|e| e.team == Team::Hostile)
            .expect("hostile spawned");
        assert_ne!(host_def.dir, host_up.dir, "FacingPolicy swap must change hostile facing");
        assert_eq!(host_up.dir, Dir::Up);
        assert_ne!(b_default_face.state_hash(), b_up_face.state_hash());

        // 8. Swapping back to SimpleRules reproduces exact original result & hash.
        let restored = replay::run_with_rules(
            pack,
            &rp,
            Registry::new(),
            RulesBox::new(SimpleRules::default()),
            replay::DEFAULT_MAX_TICKS,
        )
        .expect("restored default run");
        let restored_res = replay::result_of(&restored);
        assert_eq!(restored_res, base_res, "swapping back to SimpleRules must restore exact result & hash");
        assert_eq!(restored.state_hash(), base_battle.state_hash());
    }
}
