//! Serializable content definitions. These types are the in-memory form of the
//! JSON documents described in `docs/CONTENT_FORMAT.md`.

use crate::fp::Fp;
use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Identifier of a definition inside a content pack.
pub type Id = String;

fn one() -> Fp {
    Fp::ONE
}
fn one_u32() -> u32 {
    1
}
fn yes() -> bool {
    true
}

/// Which team an entity belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Team {
    /// Player-controlled units and their summons.
    Player,
    /// Enemies that walk routes toward the goal.
    Hostile,
}

impl Team {
    /// The opposing team.
    pub fn other(self) -> Team {
        match self {
            Team::Player => Team::Hostile,
            Team::Hostile => Team::Player,
        }
    }
}

/// Kind of damage; decides which defense applies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DamageKind {
    /// Reduced by `def` (never below 5% of the hit).
    #[default]
    Physical,
    /// Reduced by `res` percent (never below 5% of the hit).
    Magical,
    /// Ignores all defenses.
    True,
}

/// What an attack does when it connects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttackKind {
    /// Physical damage.
    #[default]
    Physical,
    /// Magical damage.
    Magical,
    /// True damage.
    True,
    /// Heals allies instead of hurting enemies.
    Heal,
}

impl AttackKind {
    /// The damage kind, or `None` for healing attacks.
    pub fn damage_kind(self) -> Option<DamageKind> {
        match self {
            AttackKind::Physical => Some(DamageKind::Physical),
            AttackKind::Magical => Some(DamageKind::Magical),
            AttackKind::True => Some(DamageKind::True),
            AttackKind::Heal => None,
        }
    }
}

/// Primary combat statistics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stats {
    /// Maximum hit points.
    #[serde(default)]
    pub hp: Fp,
    /// Attack power.
    #[serde(default)]
    pub atk: Fp,
    /// Physical defense (flat reduction).
    #[serde(default)]
    pub def: Fp,
    /// Magical resistance in percent (0 to 100).
    #[serde(default)]
    pub res: Fp,
}

/// Deployment class. For tiles it says what may be placed there; for units it
/// says where the unit may be placed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deploy {
    /// Nothing can be deployed (tiles only).
    #[default]
    None,
    /// Ground tiles.
    Ground,
    /// Elevated tiles.
    High,
    /// Either kind.
    Any,
    /// Units that only appear through the `summon` effect.
    Summon,
}

impl Deploy {
    /// Whether a unit of class `self` may stand on a tile of class `tile`.
    pub fn fits(self, tile: Deploy) -> bool {
        match (self, tile) {
            (_, Deploy::None) | (Deploy::None, _) => false,
            (Deploy::Summon, _) => false,
            (_, Deploy::Summon) => false,
            (Deploy::Any, _) | (_, Deploy::Any) => true,
            (a, b) => a == b,
        }
    }
}

/// Movement kind of an enemy or route.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveKind {
    /// Follows walkable tiles, can be blocked.
    #[default]
    Ground,
    /// Flies in straight lines, cannot be blocked.
    Air,
}

/// Which side an aura or selector refers to, relative to the effect owner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// The opposing team.
    #[default]
    Enemies,
    /// The owner's own team.
    Allies,
    /// Both teams.
    Any,
}

/// Terrain definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TileDef {
    /// Unique id referenced from level legends.
    pub id: Id,
    /// Human readable name.
    #[serde(default)]
    pub name: String,
    /// Single character used by text renderers.
    #[serde(default)]
    pub glyph: Option<char>,
    /// Whether ground enemies can walk here.
    #[serde(default)]
    pub walkable: bool,
    /// Which units can be deployed here.
    #[serde(default)]
    pub deploy: Deploy,
    /// Optional buff applied to entities standing on the tile.
    #[serde(default)]
    pub aura: Option<TileAura>,
}

/// A buff continuously applied by a tile.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TileAura {
    /// Buff to apply.
    pub buff: Id,
    /// `enemies` affects hostile entities, `allies` player entities, `any` both.
    #[serde(default)]
    pub affects: Side,
    /// Seconds the buff lasts after the entity leaves the tile.
    #[serde(default = "default_aura_linger")]
    pub linger: Fp,
}

fn default_aura_linger() -> Fp {
    Fp::HALF
}

/// Rotation-aware range pattern of a unit. Offsets are written for a unit
/// facing right (+x); the engine rotates them for other facings. The unit's own
/// tile is always included.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RangeDef {
    /// All tiles whose center is within the radius (in tiles).
    Circle(Fp),
    /// Explicit tile offsets `[dx, dy]`.
    Tiles(Vec<[i32; 2]>),
    /// Rectangle: `front` tiles ahead, `back` tiles behind, `half_width` tiles
    /// to each side.
    Rect {
        /// Tiles ahead of the unit.
        front: i32,
        /// Tiles behind the unit.
        #[serde(default)]
        back: i32,
        /// Tiles to each side.
        #[serde(default)]
        half_width: i32,
    },
}

impl Default for RangeDef {
    fn default() -> Self {
        RangeDef::Tiles(vec![[1, 0]])
    }
}

impl RangeDef {
    /// Expands to a sorted, de-duplicated list of offsets that always
    /// contains `[0, 0]`.
    pub fn offsets(&self) -> Vec<(i32, i32)> {
        let mut v: Vec<(i32, i32)> = vec![(0, 0)];
        match self {
            RangeDef::Circle(r) => {
                let ri = r.ceil_int() as i32;
                let r2 = r.mul(*r);
                for dy in -ri..=ri {
                    for dx in -ri..=ri {
                        let d2 = Fp::from_int((dx * dx + dy * dy) as i64);
                        if d2 <= r2 {
                            v.push((dx, dy));
                        }
                    }
                }
            }
            RangeDef::Tiles(t) => v.extend(t.iter().map(|o| (o[0], o[1]))),
            RangeDef::Rect {
                front,
                back,
                half_width,
            } => {
                for dx in -*back..=*front {
                    for dy in -*half_width..=*half_width {
                        v.push((dx, dy));
                    }
                }
            }
        }
        v.sort();
        v.dedup();
        v
    }
}

/// Attack behavior shared by units and enemies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttackDef {
    /// Damage or heal.
    #[serde(default)]
    pub kind: AttackKind,
    /// Number of targets per attack.
    #[serde(default = "one_u32")]
    pub count: u32,
    /// Radius around the primary target that also takes the damage.
    #[serde(default)]
    pub splash: Fp,
    /// Projectile speed in tiles per second; zero means instant.
    #[serde(default)]
    pub projectile_speed: Fp,
    /// Whether flying targets can be hit.
    #[serde(default = "yes")]
    pub hits_air: bool,
    /// Whether ground targets can be hit.
    #[serde(default = "yes")]
    pub hits_ground: bool,
    /// Effects executed on every target that is hit. Use `"to": "target"` to
    /// address the victim.
    #[serde(default)]
    pub on_hit: Vec<Effect>,
    /// Enemies only: attack radius in tiles. Zero means the enemy only attacks
    /// the unit that blocks it.
    #[serde(default)]
    pub radius: Fp,
    /// Enemies only: stop walking while a target is in range.
    #[serde(default)]
    pub stop_to_attack: bool,
}

impl Default for AttackDef {
    fn default() -> Self {
        AttackDef {
            kind: AttackKind::Physical,
            count: 1,
            splash: Fp::ZERO,
            projectile_speed: Fp::ZERO,
            hits_air: true,
            hits_ground: true,
            on_hit: Vec::new(),
            radius: Fp::ZERO,
            stop_to_attack: false,
        }
    }
}

/// Deployable (or summoned) unit definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitDef {
    /// Unique id.
    pub id: Id,
    /// Human readable name.
    #[serde(default)]
    pub name: String,
    /// Single character used by text renderers.
    #[serde(default)]
    pub glyph: Option<char>,
    /// Free-form class label, usable by selector filters.
    #[serde(default)]
    pub class: String,
    /// Placement rule.
    pub deploy: Deploy,
    /// Cost to deploy.
    #[serde(default)]
    pub cost: i32,
    /// Seconds before a retreated or fallen unit can be deployed again.
    #[serde(default)]
    pub redeploy: Fp,
    /// Fraction of the cost refunded on retreat.
    #[serde(default = "default_refund")]
    pub retreat_refund: Fp,
    /// How many ground enemies the unit can hold at once.
    #[serde(default = "one_u32")]
    pub block: u32,
    /// Base stats.
    pub stats: Stats,
    /// Seconds between attacks.
    #[serde(default = "one")]
    pub attack_interval: Fp,
    /// Range pattern (facing right).
    #[serde(default)]
    pub range: RangeDef,
    /// Attack behavior.
    #[serde(default)]
    pub attack: AttackDef,
    /// Skill ids.
    #[serde(default)]
    pub skills: Vec<Id>,
    /// Buffs applied permanently on deployment.
    #[serde(default)]
    pub passives: Vec<Id>,
    /// Free-form tags usable by selector filters.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Summons only: seconds until the unit disappears (0 = permanent).
    #[serde(default)]
    pub lifetime: Fp,
    /// Name of a custom behavior handler.
    #[serde(default)]
    pub behavior: Option<String>,
}

fn default_refund() -> Fp {
    Fp::HALF
}

/// Enemy definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnemyDef {
    /// Unique id.
    pub id: Id,
    /// Human readable name.
    #[serde(default)]
    pub name: String,
    /// Single character used by text renderers.
    #[serde(default)]
    pub glyph: Option<char>,
    /// Ground or air.
    #[serde(default, rename = "move")]
    pub move_kind: MoveKind,
    /// Tiles per second.
    pub speed: Fp,
    /// Lives lost when the enemy reaches the goal.
    #[serde(default = "one_i32")]
    pub leak_cost: i32,
    /// Base stats.
    pub stats: Stats,
    /// Seconds between attacks.
    #[serde(default = "one")]
    pub attack_interval: Fp,
    /// Attack behavior.
    #[serde(default)]
    pub attack: AttackDef,
    /// Skill ids.
    #[serde(default)]
    pub skills: Vec<Id>,
    /// Buffs applied permanently on spawn.
    #[serde(default)]
    pub passives: Vec<Id>,
    /// Free-form tags usable by selector filters.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Name of a custom behavior handler.
    #[serde(default)]
    pub behavior: Option<String>,
}

fn one_i32() -> i32 {
    1
}

/// How a skill accumulates SP.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpGain {
    /// `rate` per second.
    #[default]
    Time,
    /// `rate` per attack made.
    Attack,
    /// `rate` per time the owner is hit.
    Hit,
    /// Never charges by itself (use `gain_sp` effects).
    None,
}

/// SP rule of a skill.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpDef {
    /// Source of SP.
    #[serde(default)]
    pub gain: SpGain,
    /// SP per second or per event.
    #[serde(default = "one")]
    pub rate: Fp,
    /// SP needed to start the skill.
    pub cost: Fp,
    /// SP at deployment or spawn.
    #[serde(default)]
    pub initial: Fp,
}

/// Who starts a skill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    /// Started by a player command (units only; enemies never use manual).
    #[default]
    Manual,
    /// Starts as soon as SP is full and the conditions hold.
    Auto,
}

/// Additional start conditions of a skill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillCond {
    /// Only start while the owner's hp ratio is below this value.
    #[serde(default)]
    pub hp_below: Option<Fp>,
}

/// Skill definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillDef {
    /// Unique id.
    pub id: Id,
    /// Human readable name.
    #[serde(default)]
    pub name: String,
    /// Charge rule.
    pub sp: SpDef,
    /// Manual or automatic.
    #[serde(default)]
    pub trigger: Trigger,
    /// Active duration in seconds; zero for instant skills.
    #[serde(default)]
    pub duration: Fp,
    /// Only start when at least one target is in range / reach.
    #[serde(default)]
    pub needs_target: bool,
    /// Extra conditions.
    #[serde(default)]
    pub when: SkillCond,
    /// Effects executed when the skill starts.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// Effects executed when a timed skill ends.
    #[serde(default)]
    pub end_effects: Vec<Effect>,
}

/// Entity statistic a modifier can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stat {
    /// Maximum hp.
    MaxHp,
    /// Attack power.
    Atk,
    /// Physical defense.
    Def,
    /// Magical resistance (percent).
    Res,
    /// Seconds between attacks.
    AttackInterval,
    /// Movement speed (enemies).
    MoveSpeed,
    /// Block count (units).
    Block,
    /// SP gain multiplier.
    SpRate,
    /// Multiplier on damage taken (base 1).
    DamageTaken,
    /// Multiplier on damage dealt (base 1).
    DamageDealt,
}

/// How a modifier combines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModOp {
    /// Added to the base value.
    Add,
    /// Percentage of the base value (0.2 = +20%), summed with other scales.
    Scale,
    /// Final multiplier.
    Mul,
}

/// One stat modifier.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Modifier {
    /// Target stat.
    pub stat: Stat,
    /// Combination rule.
    pub op: ModOp,
    /// Amount.
    pub value: Fp,
}

/// Status flag granted by a buff.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    /// Cannot move, attack or use skills.
    Stun,
    /// Cannot move.
    Root,
    /// Cannot attack.
    Disarm,
    /// Cannot start skills.
    Silence,
    /// Takes no damage.
    Invulnerable,
}

/// Re-application rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stacking {
    /// A new application resets the duration.
    #[default]
    Refresh,
    /// A new application adds a stack (up to `max_stacks`) and resets the duration.
    Stack,
    /// Every application is a separate instance.
    Independent,
    /// New applications are ignored while the buff is present.
    Ignore,
}

/// Periodic effect of a buff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Periodic {
    /// Seconds between executions.
    pub every: Fp,
    /// Effects executed with the buff holder as owner.
    pub effects: Vec<Effect>,
}

/// Event a buff can react to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerEvent {
    /// The buff was just applied.
    Apply,
    /// The buff ran out.
    Expire,
    /// The holder dealt damage (trigger entity = victim).
    Hit,
    /// The holder took damage (trigger entity = attacker).
    Hurt,
    /// The holder killed something (trigger entity = victim).
    Kill,
    /// The holder died (trigger entity = killer).
    Death,
}

/// Event-triggered effect list of a buff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnEvent {
    /// Triggering event.
    pub event: TriggerEvent,
    /// Probability that the effects run (default 1).
    #[serde(default = "one")]
    pub chance: Fp,
    /// Effects.
    pub effects: Vec<Effect>,
}

/// Buff definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuffDef {
    /// Unique id.
    pub id: Id,
    /// Human readable name.
    #[serde(default)]
    pub name: String,
    /// Free-form tags (`remove_buff` can address them).
    #[serde(default)]
    pub tags: Vec<String>,
    /// Default duration in seconds; zero means permanent.
    #[serde(default)]
    pub duration: Fp,
    /// Re-application rule.
    #[serde(default)]
    pub stacking: Stacking,
    /// Maximum stacks for `stack`.
    #[serde(default = "default_max_stacks")]
    pub max_stacks: u32,
    /// Stat modifiers.
    #[serde(default)]
    pub mods: Vec<Modifier>,
    /// Status flags.
    #[serde(default)]
    pub flags: Vec<Flag>,
    /// Periodic effects.
    #[serde(default)]
    pub periodic: Vec<Periodic>,
    /// Event-triggered effects.
    #[serde(default)]
    pub on: Vec<OnEvent>,
}

fn default_max_stacks() -> u32 {
    1
}

/// A quantity computed from the effect owner and target when an effect fires.
/// In JSON: a plain number (flat) or an object with any of the keys below, whose
/// terms are summed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Amount {
    /// Constant term.
    pub flat: Fp,
    /// Multiple of the owner's attack.
    pub atk: Fp,
    /// Multiple of the owner's maximum hp.
    pub max_hp: Fp,
    /// Multiple of the owner's current hp.
    pub hp: Fp,
    /// Multiple of the target's maximum hp.
    pub target_max_hp: Fp,
    /// Multiple of the target's current hp.
    pub target_hp: Fp,
}

impl<'de> Deserialize<'de> for Amount {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Amount, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Num(Fp),
            Obj(AmountObj),
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct AmountObj {
            #[serde(default)]
            flat: Fp,
            #[serde(default)]
            atk: Fp,
            #[serde(default)]
            max_hp: Fp,
            #[serde(default)]
            hp: Fp,
            #[serde(default)]
            target_max_hp: Fp,
            #[serde(default)]
            target_hp: Fp,
        }
        Ok(match Raw::deserialize(d)? {
            Raw::Num(n) => Amount {
                flat: n,
                ..Amount::default()
            },
            Raw::Obj(o) => Amount {
                flat: o.flat,
                atk: o.atk,
                max_hp: o.max_hp,
                hp: o.hp,
                target_max_hp: o.target_max_hp,
                target_hp: o.target_hp,
            },
        })
    }
}

/// Where a selector starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    /// The effect owner.
    #[default]
    #[serde(rename = "self")]
    Owner,
    /// The target of the attack or event that fired the effect.
    #[serde(rename = "target")]
    Target,
    /// The other party of a buff event (attacker, victim, killer).
    #[serde(rename = "trigger")]
    Trigger,
    /// Entities within `radius` tiles of the owner.
    #[serde(rename = "area_self")]
    AreaSelf,
    /// Entities within `radius` tiles of the target.
    #[serde(rename = "area_target")]
    AreaTarget,
    /// Entities inside the owner's range pattern (units) or attack radius.
    #[serde(rename = "range")]
    Range,
    /// Every entity on the battlefield.
    #[serde(rename = "all")]
    All,
}

/// Ordering applied before the limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// Entity id (spawn order).
    #[default]
    Id,
    /// Closest to the selector center.
    Nearest,
    /// Lowest hp ratio first.
    LowestHpRatio,
    /// Highest current hp first.
    HighestHp,
    /// Enemies closest to the goal first.
    MostAdvanced,
}

/// Target filter.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    /// Entity must carry at least one of these tags.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Entity class (units) must equal this.
    #[serde(default)]
    pub class: Option<String>,
    /// `true` for air only, `false` for ground only.
    #[serde(default)]
    pub flying: Option<bool>,
    /// Hp ratio must be below this.
    #[serde(default)]
    pub hp_below: Option<Fp>,
    /// Excludes the owner.
    #[serde(default)]
    pub not_self: bool,
}

/// Chooses the targets of an effect. A bare string is shorthand for a scope:
/// `"to": "target"`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Selector {
    /// Starting point.
    pub scope: Scope,
    /// Team relative to the owner.
    pub side: Side,
    /// Radius for the `area_*` scopes.
    pub radius: Fp,
    /// Filter.
    pub filter: Filter,
    /// Ordering.
    pub order: Order,
    /// Maximum number of results (0 = unlimited).
    pub limit: u32,
}

impl<'de> Deserialize<'de> for Selector {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Selector, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Obj {
            #[serde(default)]
            scope: Scope,
            #[serde(default)]
            side: Side,
            #[serde(default)]
            radius: Fp,
            #[serde(default)]
            filter: Filter,
            #[serde(default)]
            order: Order,
            #[serde(default)]
            limit: u32,
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Short(String),
            Obj(Obj),
        }
        match Raw::deserialize(d)? {
            Raw::Short(s) => {
                let scope = match s.as_str() {
                    "self" => Scope::Owner,
                    "target" => Scope::Target,
                    "trigger" => Scope::Trigger,
                    "all" => Scope::All,
                    "range" => Scope::Range,
                    other => {
                        return Err(de::Error::custom(format!(
                            "unknown selector shorthand `{other}`"
                        )))
                    }
                };
                Ok(Selector {
                    scope,
                    ..Selector::default()
                })
            }
            Raw::Obj(o) => Ok(Selector {
                scope: o.scope,
                side: o.side,
                radius: o.radius,
                filter: o.filter,
                order: o.order,
                limit: o.limit,
            }),
        }
    }
}

/// Something that happens. See `docs/CONTENT_FORMAT.md` for each variant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    /// Deal damage.
    Damage {
        /// Damage amount before defenses.
        amount: Amount,
        /// Damage kind.
        #[serde(default)]
        kind: DamageKind,
        /// Targets.
        #[serde(default)]
        to: Selector,
    },
    /// Restore hp.
    Heal {
        /// Amount healed.
        amount: Amount,
        /// Targets.
        #[serde(default)]
        to: Selector,
    },
    /// Apply a buff.
    Buff {
        /// Buff id.
        id: Id,
        /// Overrides the buff's default duration (seconds).
        #[serde(default)]
        duration: Option<Fp>,
        /// Stacks to add (default 1).
        #[serde(default)]
        stacks: Option<u32>,
        /// Targets.
        #[serde(default)]
        to: Selector,
    },
    /// Remove buffs by id or tag.
    RemoveBuff {
        /// Buff id to remove.
        #[serde(default)]
        id: Option<Id>,
        /// Remove every buff with this tag.
        #[serde(default)]
        tag: Option<String>,
        /// Targets.
        #[serde(default)]
        to: Selector,
    },
    /// Add an absorbing shield.
    Shield {
        /// Shield amount.
        amount: Amount,
        /// Targets.
        #[serde(default)]
        to: Selector,
    },
    /// Move ground enemies along their route: positive pushes back, negative
    /// pulls forward (tiles).
    Displace {
        /// Distance in tiles.
        tiles: Fp,
        /// Targets.
        #[serde(default)]
        to: Selector,
    },
    /// Summon units of the owner's team on free tiles near the owner.
    Summon {
        /// Unit id (must have `"deploy": "summon"`).
        unit: Id,
        /// Number of summons.
        #[serde(default = "one_u32")]
        count: u32,
    },
    /// Spawn hostile enemies at the owner's position.
    Spawn {
        /// Enemy id.
        enemy: Id,
        /// Number of enemies.
        #[serde(default = "one_u32")]
        count: u32,
    },
    /// Give the player deployment cost.
    GainCost {
        /// Cost amount.
        amount: Fp,
    },
    /// Give SP to every skill of the targets.
    GainSp {
        /// SP amount.
        amount: Fp,
        /// Targets.
        #[serde(default)]
        to: Selector,
    },
    /// Invoke a handler registered by the host.
    Custom {
        /// Handler name.
        name: String,
        /// Parameters passed through unchanged.
        #[serde(default)]
        params: serde_json::Value,
        /// Targets handed to the handler.
        #[serde(default)]
        to: Selector,
    },
}

/// Pack manifest (`pack.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Pack id.
    pub id: Id,
    /// Display name.
    #[serde(default)]
    pub name: String,
    /// Pack version string.
    #[serde(default)]
    pub version: String,
    /// Content format version; must be 1.
    pub format: u32,
    /// Free text.
    #[serde(default)]
    pub description: String,
}

/// Map section of a level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapDef {
    /// Maps each character used in `rows` to a tile id.
    pub legend: BTreeMap<String, Id>,
    /// Rows of equal length, top row first. Tile `(x, y)` is character `x`
    /// of row `y`.
    pub rows: Vec<String>,
    /// One-way teleporters for ground enemies.
    #[serde(default)]
    pub teleports: Vec<TeleportDef>,
}

/// A teleporter: ground enemies reaching `from` continue at `to`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeleportDef {
    /// Entrance tile.
    pub from: [i32; 2],
    /// Exit tile.
    pub to: [i32; 2],
}

/// Route checkpoint.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutePoint {
    /// Tile.
    pub at: [i32; 2],
    /// Seconds an enemy waits here.
    #[serde(default)]
    pub wait: Fp,
}

/// Enemy route.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteDef {
    /// Ground or air.
    #[serde(default, rename = "move")]
    pub move_kind: MoveKind,
    /// First point is the spawn, last point is the goal.
    pub points: Vec<RoutePoint>,
}

/// Conditions evaluated when a scheduled spawn is due.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpawnCond {
    /// At least this many lives lost so far.
    #[serde(default)]
    pub leaked_at_least: Option<u32>,
    /// At most this many lives lost so far.
    #[serde(default)]
    pub leaked_at_most: Option<u32>,
    /// At most this many enemies alive.
    #[serde(default)]
    pub alive_at_most: Option<u32>,
    /// At least this many enemies alive.
    #[serde(default)]
    pub alive_at_least: Option<u32>,
}

/// Weighted alternative of a random spawn group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChooseEntry {
    /// Enemy id.
    pub enemy: Id,
    /// Route id.
    pub route: Id,
    /// Relative weight.
    #[serde(default = "one_u32")]
    pub weight: u32,
}

/// One spawn action of a fragment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpawnAction {
    /// Seconds after the fragment starts.
    #[serde(default)]
    pub delay: Fp,
    /// Enemy id (omit when using `choose`).
    #[serde(default)]
    pub enemy: Option<Id>,
    /// Route id (omit when using `choose`).
    #[serde(default)]
    pub route: Option<Id>,
    /// Number of enemies.
    #[serde(default = "one_u32")]
    pub count: u32,
    /// Seconds between consecutive spawns.
    #[serde(default)]
    pub interval: Fp,
    /// Random weighted choice evaluated per spawn.
    #[serde(default)]
    pub choose: Vec<ChooseEntry>,
    /// Spawn only when the condition holds at spawn time.
    #[serde(default)]
    pub condition: Option<SpawnCond>,
}

/// A group of actions starting at an offset inside a wave.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FragmentDef {
    /// Seconds after the wave starts.
    #[serde(default)]
    pub delay: Fp,
    /// Actions.
    pub actions: Vec<SpawnAction>,
}

/// A wave. Wave start times accumulate: a wave starts `delay` seconds after the
/// previous wave started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaveDef {
    /// Seconds after the previous wave started.
    #[serde(default)]
    pub delay: Fp,
    /// Fragments.
    pub fragments: Vec<FragmentDef>,
}

/// Level definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelDef {
    /// Unique id.
    pub id: Id,
    /// Human readable name.
    #[serde(default)]
    pub name: String,
    /// Short description for level pickers.
    #[serde(default)]
    pub description: String,
    /// Map.
    pub map: MapDef,
    /// Routes by id.
    pub routes: BTreeMap<Id, RouteDef>,
    /// Waves.
    pub waves: Vec<WaveDef>,
    /// Starting cost.
    #[serde(default)]
    pub start_cost: Fp,
    /// Cost cap.
    #[serde(default = "default_max_cost")]
    pub max_cost: Fp,
    /// Cost gained per second.
    #[serde(default = "one")]
    pub cost_regen: Fp,
    /// Lives.
    #[serde(default = "default_lives")]
    pub life_points: u32,
    /// Maximum number of units on the field at once.
    #[serde(default)]
    pub deploy_limit: Option<u32>,
    /// Defeat when this many seconds pass without a win.
    #[serde(default)]
    pub time_limit: Option<Fp>,
    /// Suggested squad (unit ids) for pickers and the built-in AI.
    #[serde(default)]
    pub suggested_squad: Vec<Id>,
}

fn default_max_cost() -> Fp {
    Fp::from_int(99)
}
fn default_lives() -> u32 {
    3
}
