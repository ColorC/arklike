//! Read-only views of battle state for renderers and AI.

use super::*;
use crate::pack::content::model::{Team, Trigger};

/// A buff as shown to observers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuffView {
    /// Buff id.
    pub id: String,
    /// Stacks.
    pub stacks: u32,
    /// Seconds left; `None` for permanent buffs.
    pub seconds_left: Option<Fp>,
}

/// A skill slot as shown to observers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkillView {
    /// Skill id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Current SP.
    pub sp: Fp,
    /// SP needed.
    pub sp_cost: Fp,
    /// Whether the skill is running.
    pub active: bool,
    /// Whether a `skill` command would currently be accepted.
    pub ready: bool,
    /// Whether the skill is started by commands.
    pub manual: bool,
}

/// An entity as shown to observers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntityView {
    /// Entity id.
    pub id: u32,
    /// Team.
    pub team: Team,
    /// Definition id.
    pub def: String,
    /// Display name.
    pub name: String,
    /// Glyph for text renderers.
    pub glyph: char,
    /// Position in tile coordinates.
    pub pos: (Fp, Fp),
    /// Tile of units, `None` for enemies.
    pub tile: Option<[i32; 2]>,
    /// Facing of units.
    pub dir: crate::pack::map::Dir,
    /// Current hp.
    pub hp: Fp,
    /// Maximum hp after modifiers.
    pub max_hp: Fp,
    /// Shield amount.
    pub shield: Fp,
    /// Whether the entity flies.
    pub flying: bool,
    /// Blocking unit id (enemies) or 0.
    pub blocked_by: u32,
    /// Buffs.
    pub buffs: Vec<BuffView>,
    /// Skills.
    pub skills: Vec<SkillView>,
    /// Attack range tiles of a unit (absolute coordinates).
    pub range: Vec<[i32; 2]>,
}

/// A projectile as shown to observers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectileView {
    /// Projectile id.
    pub id: u32,
    /// Position.
    pub pos: (Fp, Fp),
    /// Team of the shooter.
    pub team: Team,
}

/// A squad slot as shown to observers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SquadView {
    /// Unit id.
    pub unit: String,
    /// Display name.
    pub name: String,
    /// Glyph.
    pub glyph: char,
    /// Cost.
    pub cost: i32,
    /// Remaining re-deploy seconds.
    pub cooldown_seconds: Fp,
    /// Entity id while on the field (0 otherwise).
    pub entity: u32,
    /// Whether a deploy command with enough cost and no cool-down is possible
    /// (tile permitting).
    pub affordable: bool,
}

/// Everything an observer needs to draw or reason about the battle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BattleView {
    /// Tick counter.
    pub tick: u32,
    /// Simulated seconds.
    pub seconds: Fp,
    /// Current cost.
    pub cost: Fp,
    /// Cost cap.
    pub max_cost: Fp,
    /// Remaining lives.
    pub lives: u32,
    /// Starting lives.
    pub max_lives: u32,
    /// Result so far.
    pub outcome: Outcome,
    /// Index (1-based) of the wave that started last; 0 before the first.
    pub wave: u32,
    /// Number of waves in the level.
    pub total_waves: u32,
    /// Enemies alive plus enemies still scheduled.
    pub enemies_remaining: u32,
    /// Entities in id order.
    pub entities: Vec<EntityView>,
    /// Projectiles in flight.
    pub projectiles: Vec<ProjectileView>,
    /// Squad slots.
    pub squad: Vec<SquadView>,
}

/// Static description of the map, for renderers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapView {
    /// Width in tiles.
    pub width: i32,
    /// Height in tiles.
    pub height: i32,
    /// Row-major tile ids.
    pub tiles: Vec<String>,
    /// Row-major single-character glyphs.
    pub glyphs: Vec<char>,
    /// Row-major deploy classes (`none`, `ground`, `high`, `any`).
    pub deploy: Vec<String>,
    /// Row-major walkability.
    pub walkable: Vec<bool>,
    /// Routes as lists of positions, by route id.
    pub routes: BTreeMap<String, Vec<(Fp, Fp)>>,
    /// Teleporter pairs.
    pub teleports: Vec<([i32; 2], [i32; 2])>,
}

impl Battle {
    /// Builds a read-only snapshot of the visible state.
    pub fn view(&self) -> BattleView {
        let c = &self.content;
        let level = self.level();
        let tps = self.tps() as i64;
        let mut entities = Vec::with_capacity(self.s.entities.len());
        for (ix, e) in self.s.entities.iter().enumerate() {
            if !e.alive {
                continue;
            }
            let (def_id, name, glyph) = match e.team {
                Team::Player => {
                    let d = &c.units[e.def as usize];
                    (d.id.clone(), d.name.clone(), d.glyph)
                }
                Team::Hostile => {
                    let d = &c.enemies[e.def as usize];
                    (d.id.clone(), d.name.clone(), d.glyph)
                }
            };
            let glyph = glyph.unwrap_or_else(|| def_id.chars().next().unwrap_or('?'));
            let buffs = e
                .buffs
                .iter()
                .map(|b| BuffView {
                    id: c.buffs[b.def as usize].id.clone(),
                    stacks: b.stacks,
                    seconds_left: (b.remaining >= 0)
                        .then(|| Fp::from_ratio(b.remaining as i64, tps)),
                })
                .collect();
            let skills = e
                .skills
                .iter()
                .enumerate()
                .map(|(slot, st)| {
                    let sk = &c.skills[st.skill as usize];
                    let manual = sk.trigger == Trigger::Manual && e.team == Team::Player;
                    let ready = manual
                        && self
                            .check(&Command::Skill {
                                at: [e.tile.0, e.tile.1],
                                slot,
                            })
                            .is_ok();
                    SkillView {
                        id: sk.id.clone(),
                        name: sk.name.clone(),
                        sp: st.sp,
                        sp_cost: sk.sp.cost,
                        active: st.active_left > 0,
                        ready,
                        manual,
                    }
                })
                .collect();
            let range = if e.team == Team::Player {
                c.unit_ranges[e.def as usize].by_dir[e.dir.index()]
                    .iter()
                    .map(|&(dx, dy)| [e.tile.0 + dx, e.tile.1 + dy])
                    .collect()
            } else {
                Vec::new()
            };
            entities.push(EntityView {
                id: e.id,
                team: e.team,
                def: def_id,
                name,
                glyph,
                pos: e.pos,
                tile: (e.team == Team::Player).then_some([e.tile.0, e.tile.1]),
                dir: e.dir,
                hp: e.hp,
                max_hp: self.max_hp(ix),
                shield: e.shield,
                flying: self.is_flying(e),
                blocked_by: e.blocked_by,
                buffs,
                skills,
                range,
            });
        }
        let squad = self
            .s
            .squad
            .iter()
            .map(|s| {
                let d = &c.units[s.unit as usize];
                SquadView {
                    unit: d.id.clone(),
                    name: d.name.clone(),
                    glyph: d
                        .glyph
                        .unwrap_or_else(|| d.id.chars().next().unwrap_or('?')),
                    cost: d.cost,
                    cooldown_seconds: Fp::from_ratio(s.cooldown as i64, tps),
                    entity: s.entity,
                    affordable: s.entity == 0
                        && s.cooldown == 0
                        && self.s.cost >= Fp::from_int(d.cost as i64),
                }
            })
            .collect();
        let pending = level.schedule[self.s.next_sched..]
            .iter()
            .filter(|s| matches!(s.kind, crate::pack::content::ScheduleKind::Spawn { .. }))
            .count();
        let alive = self
            .s
            .entities
            .iter()
            .filter(|e| e.alive && e.team == Team::Hostile)
            .count();
        BattleView {
            tick: self.s.tick,
            seconds: Fp::from_ratio(self.s.tick as i64, tps),
            cost: self.s.cost,
            max_cost: level.def.max_cost,
            lives: self.s.lives,
            max_lives: level.def.life_points,
            outcome: self.s.outcome,
            wave: self.s.current_wave,
            total_waves: level.def.waves.len() as u32,
            enemies_remaining: (pending + alive) as u32,
            entities,
            projectiles: self
                .s
                .projectiles
                .iter()
                .map(|p| ProjectileView {
                    id: p.id,
                    pos: p.pos,
                    team: p.src_team,
                })
                .collect(),
            squad,
        }
    }

    /// Static map description for the battle's level (reflecting active route-smoothing policy).
    pub fn map_view(&self) -> MapView {
        let mut mv = map_view_of(&self.content, self.level);
        let l = self.level();
        mv.routes.clear();
        for (i, id) in l.route_ids.iter().enumerate() {
            if let Some(r) = self.routes.get(i) {
                mv.routes.insert(id.clone(), r.points.clone());
            }
        }
        mv
    }
}

/// Static map description of a level of a pack.
pub fn map_view_of(c: &ContentPack, level: usize) -> MapView {
    let l = &c.levels[level];
    let mut tiles = Vec::new();
    let mut glyphs = Vec::new();
    let mut deploy = Vec::new();
    for &cell in &l.grid.cells {
        let t = &c.tiles[cell as usize];
        tiles.push(t.id.clone());
        glyphs.push(t.glyph.unwrap_or('.'));
        deploy.push(
            match t.deploy {
                crate::pack::content::model::Deploy::None => "none",
                crate::pack::content::model::Deploy::Ground => "ground",
                crate::pack::content::model::Deploy::High => "high",
                crate::pack::content::model::Deploy::Any => "any",
                crate::pack::content::model::Deploy::Summon => "none",
            }
            .to_string(),
        );
    }
    let mut routes = BTreeMap::new();
    for (i, id) in l.route_ids.iter().enumerate() {
        let r = &l.routes[i];
        let pts = r.points.clone();
        routes.insert(id.clone(), pts);
    }
    MapView {
        width: l.grid.w,
        height: l.grid.h,
        tiles,
        glyphs,
        deploy,
        walkable: l.walkable.clone(),
        routes,
        teleports: l.def.map.teleports.iter().map(|t| (t.from, t.to)).collect(),
    }
}
