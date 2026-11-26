//! Plain data types of a running battle: commands, events, entities.

use crate::pack::content::model::{AttackKind, DamageKind, Team};
use crate::fp::Fp;
use crate::pack::map::Dir;
use serde::{Deserialize, Serialize};

/// Result of a battle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Still being played.
    #[default]
    Running,
    /// All enemies were defeated while lives remained.
    Won,
    /// Lives ran out or the time limit passed.
    Lost,
}

/// Player command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "cmd")]
pub enum Command {
    /// Deploy a squad unit.
    Deploy {
        /// Unit definition id.
        unit: String,
        /// Target tile `[x, y]`.
        at: [i32; 2],
        /// Facing.
        #[serde(default)]
        dir: Dir,
    },
    /// Retreat the unit standing on a tile.
    Retreat {
        /// Tile `[x, y]`.
        at: [i32; 2],
    },
    /// Start a manual skill of the unit standing on a tile.
    Skill {
        /// Tile `[x, y]`.
        at: [i32; 2],
        /// Skill slot of the unit (default 0).
        #[serde(default)]
        slot: usize,
    },
}

/// Why a command was refused. A refused command changes nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "reason")]
pub enum Reject {
    /// The battle already ended.
    BattleOver,
    /// The unit id is not in the content pack.
    UnknownUnit,
    /// The unit is not part of the squad.
    NotInSquad,
    /// The unit is already on the field.
    AlreadyDeployed,
    /// The unit is waiting out its re-deploy delay.
    OnCooldown {
        /// Remaining ticks.
        ticks: u32,
    },
    /// Not enough cost.
    NotEnoughCost,
    /// The tile is outside the map.
    OutOfBounds,
    /// The tile cannot host this unit.
    TileNotDeployable,
    /// Another unit already stands on the tile.
    TileOccupied,
    /// The level's deploy limit was reached.
    DeployLimitReached,
    /// No unit of the player stands on the tile.
    NoUnitThere,
    /// The unit has no such skill slot.
    NoSuchSkill,
    /// The skill is not started by commands.
    SkillNotManual,
    /// The skill does not have enough SP.
    SkillNotReady,
    /// The skill is already running.
    SkillActive,
    /// The unit is silenced or stunned.
    Silenced,
    /// The skill needs a target in range and there is none.
    NoTarget,
}

impl std::fmt::Display for Reject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reject::BattleOver => write!(f, "the battle is over"),
            Reject::UnknownUnit => write!(f, "unknown unit"),
            Reject::NotInSquad => write!(f, "the unit is not in the squad"),
            Reject::AlreadyDeployed => write!(f, "the unit is already on the field"),
            Reject::OnCooldown { ticks } => {
                write!(f, "the unit can be deployed again in {ticks} ticks")
            }
            Reject::NotEnoughCost => write!(f, "not enough cost"),
            Reject::OutOfBounds => write!(f, "the tile is outside the map"),
            Reject::TileNotDeployable => write!(f, "the unit cannot be deployed on that tile"),
            Reject::TileOccupied => write!(f, "another unit stands on that tile"),
            Reject::DeployLimitReached => write!(f, "the deploy limit is reached"),
            Reject::NoUnitThere => write!(f, "no unit of yours stands on that tile"),
            Reject::NoSuchSkill => write!(f, "the unit has no such skill slot"),
            Reject::SkillNotManual => write!(f, "the skill is not started manually"),
            Reject::SkillNotReady => write!(f, "the skill is not charged"),
            Reject::SkillActive => write!(f, "the skill is already running"),
            Reject::Silenced => write!(f, "the unit is silenced or stunned"),
            Reject::NoTarget => write!(f, "the skill needs a target in range"),
        }
    }
}

impl std::error::Error for Reject {}

/// Command stamped with the tick at which it was applied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoggedCommand {
    /// Tick counter value when the command was applied (before the next step).
    pub tick: u32,
    /// The command.
    #[serde(flatten)]
    pub command: Command,
}

/// Something that happened in the battle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "event")]
pub enum Event {
    /// A wave started.
    WaveStarted {
        /// Wave index.
        wave: u32,
    },
    /// An enemy appeared.
    Spawned {
        /// Entity id.
        id: u32,
        /// Enemy definition index.
        def: u32,
    },
    /// A unit was deployed.
    Deployed {
        /// Entity id.
        id: u32,
        /// Unit definition index.
        def: u32,
        /// Tile.
        at: [i32; 2],
        /// Facing.
        dir: Dir,
    },
    /// A unit was withdrawn by the player.
    Retreated {
        /// Entity id.
        id: u32,
    },
    /// A summon appeared.
    Summoned {
        /// Entity id.
        id: u32,
        /// Unit definition index.
        def: u32,
        /// Summoner entity id.
        by: u32,
        /// Tile.
        at: [i32; 2],
    },
    /// An enemy was stopped by a unit.
    Blocked {
        /// Enemy id.
        enemy: u32,
        /// Blocking unit id.
        unit: u32,
    },
    /// An entity started an attack.
    Attack {
        /// Attacker id.
        src: u32,
        /// Primary target id.
        target: u32,
    },
    /// A projectile left its source.
    ProjectileLaunched {
        /// Projectile id.
        id: u32,
        /// Source id.
        src: u32,
        /// Target id.
        target: u32,
    },
    /// Damage was dealt (after defenses and shields).
    Damage {
        /// Source id (0 when none).
        src: u32,
        /// Victim id.
        target: u32,
        /// Hp lost.
        amount: Fp,
        /// Damage kind.
        kind: DamageKind,
        /// Whether this hit killed the victim.
        killed: bool,
    },
    /// Hp was restored.
    Heal {
        /// Source id.
        src: u32,
        /// Receiver id.
        target: u32,
        /// Hp restored.
        amount: Fp,
    },
    /// A buff was applied or refreshed.
    BuffApplied {
        /// Holder id.
        target: u32,
        /// Buff definition index.
        buff: u32,
        /// Stacks after application.
        stacks: u32,
    },
    /// A buff ended or was removed.
    BuffRemoved {
        /// Holder id.
        target: u32,
        /// Buff definition index.
        buff: u32,
    },
    /// A skill started.
    SkillStarted {
        /// Owner id.
        id: u32,
        /// Skill definition index.
        skill: u32,
    },
    /// A timed skill ended.
    SkillEnded {
        /// Owner id.
        id: u32,
        /// Skill definition index.
        skill: u32,
    },
    /// An entity was moved along its route.
    Displaced {
        /// Entity id.
        id: u32,
        /// Tiles moved (positive = backward).
        tiles: Fp,
    },
    /// An entity died.
    Died {
        /// Entity id.
        id: u32,
        /// Definition index.
        def: u32,
        /// Team.
        team: Team,
    },
    /// An enemy reached the goal.
    Leaked {
        /// Enemy id.
        id: u32,
        /// Lives lost.
        cost: u32,
    },
    /// The battle ended.
    Ended {
        /// Result.
        outcome: Outcome,
    },
}

/// An event with the tick it happened in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EventRecord {
    /// Tick counter value when the event happened.
    pub tick: u32,
    /// The event.
    #[serde(flatten)]
    pub event: Event,
}

/// A buff instance on an entity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuffInst {
    /// Buff definition index.
    pub def: u32,
    /// Current stacks.
    pub stacks: u32,
    /// Remaining ticks; negative for permanent.
    pub remaining: i32,
    /// Entity that applied the buff.
    pub source: u32,
    /// Ticks until each periodic effect fires.
    pub timers: Vec<i32>,
}

/// Run-time state of one skill slot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkillState {
    /// Skill definition index.
    pub skill: u32,
    /// Current SP.
    pub sp: Fp,
    /// Remaining active ticks (0 when inactive).
    pub active_left: i32,
}

/// A unit, summon or enemy on the field.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    /// Unique id (never reused, ascending in spawn order).
    pub id: u32,
    /// Team.
    pub team: Team,
    /// Index into `units` (player) or `enemies` (hostile).
    pub def: u32,
    /// Position in tile coordinates (tile centers are integers).
    pub pos: (Fp, Fp),
    /// Tile of a deployed unit.
    pub tile: (i32, i32),
    /// Facing of a deployed unit.
    pub dir: Dir,
    /// Current hp.
    pub hp: Fp,
    /// Absorbing shield.
    pub shield: Fp,
    /// Active buffs.
    pub buffs: Vec<BuffInst>,
    /// Ticks until the next attack is possible.
    pub atk_cd: i32,
    /// Skill slots.
    pub skills: Vec<SkillState>,
    /// False once killed (removed during cleanup).
    pub alive: bool,
    /// Removed because it reached the goal.
    pub leaked: bool,
    /// Who dealt the killing blow (0 = none).
    pub killer: u32,
    /// Enemy route index.
    pub route: u32,
    /// Distance travelled along the route.
    pub progress: Fp,
    /// Index of the next wait point to reach.
    pub wait_idx: u32,
    /// Remaining wait ticks.
    pub wait_left: u32,
    /// Unit currently blocking this enemy (0 = none).
    pub blocked_by: u32,
    /// Remaining lifetime ticks of a summon (negative = permanent).
    pub life_left: i32,
}

/// A projectile in flight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Projectile {
    /// Projectile id.
    pub id: u32,
    /// Source entity id.
    pub src: u32,
    /// Team of the source (the source may disappear before impact).
    pub src_team: Team,
    /// Definition index of the source.
    pub src_def: u32,
    /// Target entity id.
    pub target: u32,
    /// Position.
    pub pos: (Fp, Fp),
    /// Tiles per tick.
    pub speed: Fp,
    /// Damage (or heal) before defenses, computed at launch.
    pub amount: Fp,
    /// Attack kind.
    pub kind: AttackKind,
    /// Splash radius.
    pub splash: Fp,
}

/// Squad slot state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SquadSlot {
    /// Unit definition index.
    pub unit: u32,
    /// Remaining re-deploy ticks.
    pub cooldown: u32,
    /// Entity id while deployed (0 = not deployed).
    pub entity: u32,
}
