//! Waves / fragments / actions (backends `WaveFragmentTiming`,
//! `RandomSpawnGroup`, `HiddenGroup`, `ActionActivatePredefined`,
//! `ActionOther`, `RandomSpawnGroupPack`).

use crate::attributes::{Attr, AttrSet, N_ATTR};
use crate::backend::Mech;
use crate::battle::Battle;
use crate::data::Level;
use crate::event::{Kind, Payload, Side, Sink};
use crate::fp::Fp;
use crate::rng::LegacyRandom;
use crate::world::{Attack, EnemyComp, Mover, Uid};

/// A summoned unit waiting for its random delay (`EtDeadSpawn`).
#[derive(Clone, Copy, Debug)]
pub struct PendingSummon {
    pub at: Fp,
    pub template: usize,
    pub plan: usize,
    pub step: u16,
    pub pos: (Fp, Fp),
    pub frag_start: Fp,
    pub wave_start: Fp,
    pub summoner: Uid,
    /// C23 (`2`) d__129 state 1: the offset bound rolled at the
    /// spawn (Range(-b, b) x, then y; flag +0x58 clear), None = no roll.
    pub roll: Option<Fp>,
    /// C23: `_stopSummonIfHostDead` (+0x5a).
    pub stop_if_host_dead: bool,
    /// Counted in `wave_live` (managed && !dontBlockWave; always for C4).
    pub counted: bool,
    /// d__129: managedByScheduler controls m_managedFinalEnemies even
    /// when dontBlockWave excludes this child from m_managedWaveEnemies.
    pub managed: bool,
    /// C23: spawned by the summon node (hostUid, passable offset).
    pub node: bool,
    /// [STUB SummonEnemiesFollowMyRoute] Snapshot the host's exit flag.
    pub unharmful: Option<bool>,
}

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub wave_start: Option<Fp>,
    /// Relative to the wave origin.
    pub time: Fp,
    pub frag_start: Fp,
    pub wave: usize,
    pub frag: usize,
    pub action: usize,
    pub k: i64,
}

pub struct Scheduler {
    /// Scheduler.Init: enabled SPAWN action counts, not live enemies.
    pub total_enemies_count: i64,
    pub entries: Vec<Vec<Entry>>,
    pub post_delay: Vec<Fp>,
    pub wave: usize,
    pub cursor: usize,
    pub origin: Fp,
    pub wave_live: u32,
    pub next_origin: Option<Fp>,
    pub done: bool,
    pub refusals: Vec<(Mech, String)>,
    /// K2: per (wave, fragment, action), whether `CheckActionEnabled` keeps
    /// it and the random spawn group draw left it in (same draws as above).
    pub valid: Vec<Vec<Vec<bool>>>,
    /// K2: the native coroutine chain (`sched_k2.rs`), made on first use.
    pub k2: Option<crate::systems::sched_k2::K2Sched>,
    /// K2: live enemies a wave-end `m_managedWaveEnemies.Clear` let go of.
    pub unmanaged: Vec<Uid>,
    /// K3 (`2`): `valid` is the native action set -- the
    /// queue holds only those actions (`_DealFragment` queues the
    /// `CheckActionEnabled` actions of a fragment the preprocessor left).
    pub k3_queue: bool,
    /// No preprocessor ran (`new_unprocessed`): an empty-key random-group
    /// member is an ordinary queued action, not the drawn "nothing".
    pub unprocessed: bool,
}

impl Scheduler {
    pub fn new(level: &Level, hidden_groups: &[String], rng: &mut LegacyRandom) -> Self {
        Self::build(level, hidden_groups, rng, None)
    }

    /// K3 (`2`): the action set the native preprocessor leaves
    /// (`random_k3::preprocess`), hidden groups applied on top
    /// (`CheckActionEnabled`); the battle stream is not drawn from.
    pub fn new_k3(level: &Level, hidden_groups: &[String], picks: &[crate::snapshot::RandomGroupPick], stream_seed: i32, packs: bool, remove: bool, native_draw: bool, retain: Option<&[(String, i64)]>, native: Option<(&str, i64, i64)>) -> (Self, Vec<String>) {
        // C18 (`1`): the retain branch as read, for a topic
        // with retain keys (`data/roguelike_retain.json`).
        let c18 = match (native_draw, retain, native) {
            (true, Some(r), Some((topic, me, gt))) => crate::systems::random_k3::retain_keys(topic).map(|k| (k, r, me, gt)),
            _ => None,
        };
        let (keep, notes) = match c18 {
            Some((k, r, me, gt)) => crate::systems::random_k3::preprocess_retain_c18(level, stream_seed, packs, k, r, me, gt),
            None => crate::systems::random_k3::preprocess_retain(level, picks, stream_seed, packs, native_draw, retain),
        };
        let mut valid = keep.clone();
        for (wi, w) in level.waves.iter().enumerate() {
            for (fi, f) in w.fragments.iter().enumerate() {
                for (ai, a) in f.actions.iter().enumerate() {
                    if let Some(h) = &a.hidden {
                        if !hidden_groups.iter().any(|g| g == h) {
                            valid[wi][fi][ai] = false;
                        }
                    }
                }
            }
        }
        let mut dummy = LegacyRandom::new(0);
        let mut s = Self::build(level, hidden_groups, &mut dummy, Some(&valid));
        s.refusals.retain(|(m, _)| *m != Mech::RandomSpawnGroupPack);
        s.k3_queue = remove;
        (s, notes)
    }

    /// DefaultGameMode (`Snapshot::game_mode_type` 0): the preprocessor is
    /// `DefaultSchedulerPreprocessor` (DoPreprocess is empty), so
    /// every action of the level stays and the random spawn groups are not
    /// drawn; `_DealFragment` queues each `CheckActionEnabled` action and
    /// each executed item takes its frame. Device: RO3 3-1 test battle (P3
    /// trace 20261119-005219): both box groups activate all three members
    /// on one tile -- smbox 1, smbbox 3, smrbox 4; smbox 5, smbbox 7,
    /// smrbox 8 -- the empty-key member taking frames 2 and 6, and the
    /// first enemy is born at 10.
    pub fn new_unprocessed(level: &Level, hidden_groups: &[String]) -> Self {
        let valid: Vec<Vec<Vec<bool>>> = level.waves.iter().map(|w| w.fragments.iter().map(|f| f.actions.iter()
            .map(|a| a.hidden.as_ref().is_none_or(|h| hidden_groups.iter().any(|g| g == h))).collect()).collect()).collect();
        let mut dummy = LegacyRandom::new(0);
        let mut s = Self::build(level, hidden_groups, &mut dummy, Some(&valid));
        s.refusals.retain(|(m, _)| *m != Mech::RandomSpawnGroupPack);
        s.k3_queue = true;
        s.unprocessed = true;
        s
    }

    fn build(level: &Level, hidden_groups: &[String], rng: &mut LegacyRandom, k3_valid: Option<&Vec<Vec<Vec<bool>>>>) -> Self {
        let mut entries = Vec::new();
        let mut refusals = Vec::new();
        let mut valid_all = Vec::new();
        for (wi, w) in level.waves.iter().enumerate() {
            let mut list = Vec::new();
            let mut valid_w = Vec::new();
            let mut frag_start = w.pre_delay;
            for (fi, f) in w.fragments.iter().enumerate() {
                frag_start += f.pre_delay;
                // Resolve random spawn groups for this fragment, groups in
                // first-appearance order, one weighted draw each.
                let mut valid = vec![true; f.actions.len()];
                let mut groups: Vec<&str> = Vec::new();
                for (ai, a) in f.actions.iter().enumerate() {
                    if let Some(h) = &a.hidden {
                        if !hidden_groups.iter().any(|g| g == h) {
                            valid[ai] = false;
                        }
                    }
                    if a.pack.is_some() {
                        valid[ai] = false;
                        refusals.push((Mech::RandomSpawnGroupPack, format!("wave {wi} frag {fi} action {ai}")));
                    }
                    if let Some(g) = &a.group {
                        if !groups.contains(&g.as_str()) {
                            groups.push(g.as_str());
                        }
                    }
                }
                for g in groups {
                    if k3_valid.is_some() {
                        break;
                    }
                    let members: Vec<usize> = (0..f.actions.len())
                        .filter(|&i| f.actions[i].group.as_deref() == Some(g) && valid[i])
                        .collect();
                    let weights: Vec<i64> = members.iter().map(|&i| f.actions[i].weight).collect();
                    let chosen = rng.pick_weighted(&weights).map(|j| members[j]);
                    for &m in &members {
                        if Some(m) != chosen {
                            valid[m] = false;
                        }
                    }
                }
                valid_w.push(valid.clone());
                if let Some(m) = k3_valid {
                    // K3: the preprocessor's survivors (random_k3.rs); no
                    // draw on the battle stream, no pack refusal.
                    valid = m[wi][fi].clone();
                    *valid_w.last_mut().unwrap() = valid.clone();
                }
                let mut frag_end = frag_start;
                for (ai, a) in f.actions.iter().enumerate() {
                    if !valid[ai] {
                        continue;
                    }
                    if a.key.is_empty() {
                        continue;
                    }
                    for k in 0..a.count.max(1) {
                        let t = frag_start + a.pre_delay + a.interval.mul(Fp::from_int(k));
                        if t > frag_end {
                            frag_end = t;
                        }
                        list.push(Entry { wave_start: None, time: t, frag_start, wave: wi, frag: fi, action: ai, k });
                        if a.ty != 0 {
                            break;
                        }
                    }
                }
                frag_start = frag_end;
            }
            list.sort_by(|a, b| (a.time, a.frag, a.action, a.k).cmp(&(b.time, b.frag, b.action, b.k)));
            entries.push(list);
            valid_all.push(valid_w);
        }
        let post_delay = level.waves.iter().map(|w| w.post_delay).collect();
        let done = entries.is_empty();
        let total_enemies_count = level.waves.iter().enumerate().map(|(wi,w)| w.fragments.iter().enumerate().map(|(fi,f)| f.actions.iter().enumerate().filter(|(ai,a)| valid_all[wi][fi][*ai] && a.ty == 0 && !a.not_count_in_total && !a.enemy.is_some_and(|t| level.enemies[t].not_count_in_total)).map(|(_,a)| a.count).sum::<i64>()).sum::<i64>()).sum();
        Scheduler { total_enemies_count, entries, post_delay, wave: 0, cursor: 0, origin: Fp::ZERO, wave_live: 0, next_origin: None, done, refusals, valid: valid_all, k2: None, unmanaged: Vec::new(), k3_queue: false, unprocessed: false }
    }
}

impl<S: Sink> Battle<S> {
    /// A found-zero clip has an installed source PRE/POST coroutine clock;
    /// it keeps that source timer contract rather than the M1 approximation.
    pub(crate) fn normal_attack_native_coroutine(&self, uid: Uid, combat: bool) -> bool {
        self.world.enemy[uid as usize].is_some() && self.sm_cast_slot(uid, combat)
            .and_then(|s|s.timing).is_some_and(|t|t.has_zero_clip())
    }
    pub(crate) fn phase_scheduler(&mut self) {
        self.phase_branches();
        if !self.pending_summons.is_empty() {
            self.spawn_due_summons();
        }
        // K2: the native coroutine chain (systems/sched_k2.rs).
        {
            self.phase_scheduler_k2();
            return;
        }

    }

    pub(crate) fn execute_action(&mut self, e: Entry) {
        let a = &self.level.waves[e.wave].fragments[e.frag].actions[e.action];
        if a.ty == 7 {
            let key = a.key.clone();
            self.execute_opera_gameplay(&key);
            return;
        }
        if a.ty == 5 {
            let key = a.key.clone();
            self.display_enemy_info(&key);
            return;
        }
        if a.ty == 6 {
            let key = a.key.clone();
            // An empty key activates nothing (only queued when no
            // preprocessor removed it, `Scheduler::new_unprocessed`).
            if key.is_empty() && self.sched.unprocessed { return; }
            if let Err(e)=self.try_activate_predefined(&key) { self.refuse(Mech::ActionActivatePredefined, format!("alias {key:?}: {e}")); }
            return;
        }
        // ActionType STORY (2): the scheduler hands the key to the battle
        // story/dialog presenter, which shows the dialog while the battle
        // clock is paused. It creates no unit, consumes no route and does
        // not change the enemy count: nothing in the simulated battle changes.
        if a.ty == 2 {
            return;
        }
        if a.ty != 0 {
            let detail = format!("actionType {} key {:?} (wave {} frag {} action {})", a.ty, a.key, e.wave, e.frag, e.action);
            let mech = if a.ty == 6 { Mech::ActionActivatePredefined } else { Mech::ActionOther };
            self.refuse(mech, detail);
            return;
        }
        let Some(t) = a.enemy else { return };
        let route = a.route;
        let frag_start = self.sched.origin + e.frag_start;
        let action_id = (e.wave, e.frag, e.action);
        self.spawn_enemy(t, route, frag_start, e.wave_start.unwrap_or(self.sched.origin), action_id);
    }

    /// : lookup enemy data, publish EventPool event22 when found,
    /// then invoke the scheduler callback before the coroutine's one yield.
    /// This is the same presentation executor used by SPAWN.autoDisplayEnemyInfo;
    /// it never creates a unit, consumes a route, or changes the enemy count.
    pub(crate) fn display_enemy_info(&mut self, key: &str) {
        if self.events != crate::battle::EventLevel::Render { return; }
        let found = crate::scheduler_enemy_data::lookup(&self.level.summon_index,key).is_some();
        let key = key.to_owned();
        self.emit(Kind::EnemyInfo, None, None, || {
            let mut logic = serde_json::Map::new();
            logic.insert("key".into(), serde_json::json!(key));
            logic.insert("native_event".into(), if found { serde_json::json!(22) } else { serde_json::Value::Null });
            logic.insert("status".into(), serde_json::json!(if found { "published" } else { "missing_enemy_data" }));
            Payload::Raw { logic, pre: Default::default(), post: Default::default() }
        });
    }

    /// `SummonEnemiesFollowMyRoute` (template `enemy_dead_spawn`): queue
    /// `cnt` units of template `t` at the summoner's position, following its
    /// route from its current step; counted in the wave from now
    /// (`managedByScheduler`). RNG: delay, offset x, offset y per unit
    /// (backend `SummonRandom`).
    pub(crate) fn queue_summons(&mut self, summoner: Uid, t: usize, cnt: u32) {
        let u = summoner as usize;
        let Some(mv) = self.world.mover[u] else { return };
        let bound = Fp::from_ratio(1, 2);
        let range = Fp::from_f32(0.7);
        let base = self.world.pos[u];
        for _ in 0..cnt {
            let r = |b: &mut Self| {
                b.rng_rolls += 1;
                Fp::from_data(b.rng.next_f64())
            };
            let delay = r(self).mul(range);
            let ox = (r(self).mul(Fp::from_int(2)) - Fp::ONE).mul(bound);
            let oy = (r(self).mul(Fp::from_int(2)) - Fp::ONE).mul(bound);
            self.pending_summons.push(PendingSummon { at: self.play_time + delay, template: t, plan: mv.plan as usize, step: mv.step, pos: (base.0 + ox, base.1 + oy), frag_start: mv.fragment_start, wave_start: mv.wave_start, summoner, roll: None, stop_if_host_dead: false, counted: true, managed: true, node: false, unharmful:None });
            self.sched.wave_live += 1;
        }
    }

    /// C23 (`2`) `Nodes.SummonEnemiesFollowMyRoute.Execute`
    ///  (nodes.rs `SummonSpec`): queue the d__129 coroutines.
    /// d__129 state 0 (Scheduler running, M1: always while the battle runs)
    /// records the host's origin route and cursor index (M1: the host's
    /// plan and step now) and its uid, `OnSpawnSummonedEnemy`, then waits
    /// the delay. Returns false when the host is not an enemy or a tile
    /// is needed and none is found (the native NullReference).
    pub(crate) fn summon_follow_route(&mut self, host: Uid, s: &crate::nodes::SummonSpec) -> bool {
        let u = host as usize;
        if self.world.enemy[u].is_none() {
            return false;
        }
        let Some(t) = self.level.summon_index.iter().find(|(k, _)| *k == s.key).map(|x| x.1) else {
            self.refuse(Mech::Component, format!("SummonEnemiesFollowMyRoute enemy_key {} not loaded", s.key));
            return false;
        };
        let Some(mut mv) = self.world.mover[u] else { return false };
        // [STUB SummonEnemiesFollowMyRoute] A transformed child skips the
        // current host checkpoint while retaining subsequent route identity.
        if s.skip_checkpoint {mv.step=mv.step.saturating_add(1);mv.wait_until=None;}
        let counted = s.managed && !s.dont_block;
        let base = self.world.pos[u];
        let push = |b: &mut Self, at: Fp, pos: (Fp, Fp), roll: Option<Fp>| {
            b.pending_summons.push(PendingSummon { at, template: t, plan: mv.plan as usize, step: mv.step, pos, frag_start: mv.fragment_start, wave_start: mv.wave_start, summoner: host, roll, stop_if_host_dead: s.stop_if_host_dead, counted, managed: s.managed, node: true,unharmful:b.world.enemy[u].map(|e|e.unharmful) });
            if counted {
                b.sched.wave_live += 1;
            }
        };
        if s.only_one {
            // +0x34: the host's map position, the base delay, flag +0x58 = 1.
            let at = self.play_time + s.delay;
            push(self, at, base, None);
            return true;
        }
        let pos = if s.map_pos {
            base
        } else {
            match self.nearest_passable_tile(base, s.mask, s.outside) {
                Some(c) => crate::route::centre(c),
                None => return false,
            }
        };
        for _ in 0..s.count.max(0) {
            let delay = match s.random_delay {
                // BattleController.randomImp Range(0, `_randomDelayRange`).
                Some(range) => {
                    self.rng_rolls += 1;
                    Fp::from_data(self.rng.next_f64()).mul(range)
                }
                None => s.delay,
            };
            let at = self.play_time + delay;
            push(self, at, pos, Some(s.bound));
        }
        true
    }

    /// Scheduler.SpawnSummonedEnemyWithRuntimeRoute. This creates
    /// an independent route and cursor, never reuses the host's progress.
    pub(crate) fn summon_runtime_route(&mut self, host: Uid, source: crate::data::Cell, target: crate::data::Cell, s: &crate::nodes::RuntimeSummonSpec, offset: (Fp, Fp)) -> Option<Uid> {
        {}
        if s.always_count_as_killed {
            self.refuse(Mech::Component,"runtime route alwaysCountAsKilled statistics Host is not closed".into());return None;
        }
        let Some(t) = self.level.summon_index.iter().find(|(k,_)| *k==s.key).map(|x|x.1) else {
            self.refuse(Mech::Component,format!("SummonEnemyWithRuntimeRoute enemy_key {} not loaded",s.key));return None;
        };
        if self.plans.len() >= u16::MAX as usize {
            self.refuse(Mech::Component,"runtime route exceeds cursor index capacity".into());return None;
        }
        let mut checkpoints = vec![crate::data::Checkpoint {ty:0,cell:target,time:Fp::ZERO,reach_offset:(Fp::ZERO,Fp::ZERO),reach_distance:Fp::ZERO}];
        if s.wait>Fp::ZERO {checkpoints.push(crate::data::Checkpoint {ty:1,cell:target,time:s.wait,reach_offset:(Fp::ZERO,Fp::ZERO),reach_distance:Fp::ZERO});}
        // RouteData+0x43 is visitEveryCheckPoint, explicitly true in the
        // original scheduler. Without it the exit predicate skips wait CPs.
        let route=crate::data::Route {motion_mode:s.motion,start:source,end:target,checkpoints,allow_diagonal:true,
            visit_every_tile_center:false,visit_every_node_center:false,visit_every_check_point:true,
            spawn_offset:offset,spawn_random_range:(Fp::ZERO,Fp::ZERO)};
        let opts=crate::route::CompileOpts {teleport:true,hole_route:true,native_route:true,native_flying:true,native_no_grid:true,native_checkpoint:true,native_appear_turns:true,native_final_distance:true,native_tile_cost:true,native_tile_obstacle:true};
        let plan=match crate::route::compile_with(&self.level,&route,opts) {
            Ok(p)=>p,Err(e)=>{self.refuse(Mech::Component,format!("runtime route: {e}"));return None;}
        };
        let at=plan.start;let index=self.plans.len();
        self.level.routes.push(Some(route));self.plans.push(Some(plan));self.plan_refusals_done.push(false);
        let before=self.world.len();
        self.spawn_at_with_options(t,index,at,0,self.play_time,self.play_time,(usize::MAX,usize::MAX,usize::MAX),None,Some((s.unharmful,s.always_count_as_killed)),true);
        if self.world.len()==before {return None;}
        let uid=before as Uid;
        // The original scheduler writes hostUid after _DoSpawnEnemyInternal
        // and before its additional buffs / OnEnemySummoned callback.
        self.world.host[uid as usize]=Some(host);
        // Runtime-route creation is initially outside m_managedFinalEnemies;
        // an owning ability with managedByScheduler=true registers it later.
        self.branch_runtime.set_finish_blocker(uid,false);
        Some(uid)
    }

    /// C23 `LitePhysicsUtil.FindNearestPassableTile`: rows then
    /// columns, the tiles whose passableMask covers `mask` (`mask & ~tile
    /// == 0`), squared distance to `p` (M1: map plane; the world height of
    /// a ground host and ground tiles is the same), + a penalty on an
    /// obstacle-like tile (Tile virtual hook = slot 17 get_isObstacleLike;
    /// HoleTile true) when `outside` 假设：
    ///; the first strictly nearer one wins.
    pub(crate) fn nearest_passable_tile(&self, p: (Fp, Fp), mask: i64, outside: bool) -> Option<crate::data::Cell> {
        let mut best: Option<(Fp, crate::data::Cell)> = None;
        for row in 0..self.level.height {
            for col in 0..self.level.width {
                let c = crate::data::Cell { row, col };
                let Some(tile) = self.level.tile(c) else { continue };
                if mask & !tile.passable_mask != 0 {
                    continue;
                }
                let (dx, dy) = (Fp::from_int(col as i64) - p.0, Fp::from_int(row as i64) - p.1);
                let mut d = dx.mul(dx) + dy.mul(dy);
                if outside && tile.kind == crate::data::TileKind::Hole {
                    d = d + Fp::from_int(1_000_000);
                }
                if best.map_or(true, |(b, _)| d < b) {
                    best = Some((d, c));
                }
            }
        }
        best.map(|x| x.1)
    }

    pub(crate) fn spawn_due_summons(&mut self) {
        let now = self.play_time;
        let mut i = 0;
        while i < self.pending_summons.len() {
            if self.pending_summons[i].at <= now {
                let p = self.pending_summons.remove(i);
                if p.counted {
                    self.sched.wave_live -= 1; // re-counted by spawn_at
                }
                if !p.node {
                    self.spawn_at(p.template, p.plan, p.pos, p.step, p.frag_start, p.wave_start, (usize::MAX, usize::MAX, usize::MAX), Some(p.summoner));
                    continue;
                }
                // C23 d__129 state 1: `_stopSummonIfHostDead` and the host
                // dead -> OnSpawnSummonedEnemyFinished only.
                if p.stop_if_host_dead && !self.world.alive[p.summoner as usize] {
                    continue;
                }
                let mut pos = p.pos;
                if let Some(b) = p.roll {
                    // randomImp.Range(-b, b) twice; kept when passable
                    // 假设：
                    //.
                    let r = |s: &mut Self| {
                        s.rng_rolls += 1;
                        (Fp::from_data(s.rng.next_f64()).mul(Fp::from_int(2)) - Fp::ONE).mul(b)
                    };
                    let rx = r(self);
                    let ry = r(self);
                    let q = (pos.0 + rx, pos.1 + ry);
                    if self.level.tile(crate::world::World::cell_of(q)).is_some_and(|t| t.walkable()) {
                        pos = q;
                    }
                }
                let before = self.world.side.len();
                self.spawn_at_with_options(p.template, p.plan, pos, p.step, p.frag_start, p.wave_start, (usize::MAX, usize::MAX, usize::MAX), Some(p.summoner),p.unharmful.map(|v|(v,false)),false);
                if self.world.side.len() > before {
                    let uid = before as Uid;
                    self.world.host[before] = Some(p.summoner);
                    self.set_summoned_enemy_managed(uid, p.managed, !p.counted);
                }
            } else {
                i += 1;
            }
        }
    }

    pub(crate) fn spawn_enemy(&mut self, t: usize, route: usize, frag_start: Fp, wave_start: Fp, action_id: (usize, usize, usize)) {
        let Some(start) = self.ensure_route_plan(route).map(|p| p.start) else { return };
        self.spawn_at_with_options(t, route, start, 0, frag_start, wave_start, action_id, None, None, true);
    }

    /// Native route construction is lazy for branch and runtime-route
    /// actions. A missing plan is a recoverable source/route refusal, never
    /// a process panic. Source SPFA faults on a null target Tile;
    /// do not substitute a different pathfinder after that failure.
    pub(crate) fn ensure_route_plan(&mut self, route: usize) -> Option<&crate::route::RoutePlan> {
        if route >= self.level.routes.len() {
            self.refuse(Mech::RouteNoGridPath, format!("route {route} outside level routes"));
            return None;
        }
        if self.plans.len() <= route {
            self.plans.resize(route + 1, None);
            self.plan_refusals_done.resize(route + 1, false);
        }
        if self.plans[route].is_none() {
            let Some(r) = self.level.routes[route].as_ref() else {
                self.refuse(Mech::RouteNoGridPath, format!("route {route} is null"));
                return None;
            };
            let opts = crate::route::CompileOpts {
                teleport: true,
                hole_route: true,
                native_route: true,
                native_flying: true,
                native_no_grid: true,
                native_checkpoint: true,
                native_appear_turns: true,
                native_final_distance: true,
                native_tile_cost: true,
                native_tile_obstacle: true,
            };
            match crate::route::compile_with(&self.level, r, opts) {
                Ok(p) => self.plans[route] = Some(p),
                Err(e) => {
                    self.refuse(Mech::RouteNoGridPath, format!("route {route} compile: {e}"));
                    return None;
                }
            }
        }
        self.plans[route].as_ref()
    }

    /// Apply the ordinary Scheduler.ActionData spawn flags after the entity
    /// has been constructed. These flags are gameplay state; presentation
    /// companions never enter this path.
    pub(crate) fn apply_action_spawn_options(&mut self, uid: Uid, a: &crate::data::Action) {
        let u = uid as usize;
        if let Some(enemy) = self.world.enemy.get_mut(u).and_then(Option::as_mut) {
            if a.unharmful_and_always_count_as_killed {
                enemy.unharmful = true;
                enemy.always_count_as_killed = true;
            }
        }
        // Scheduler._DoSpawn d__128 98eba0 also applies _NotCountInTotal
        // 986960 before either registration, unlike the summon overloads.
        let excluded = a.not_count_in_total || self.world.enemy[u]
            .is_some_and(|e| self.level.enemies[e.template as usize].not_count_in_total);
        self.set_summoned_enemy_managed(uid, a.managed_by_scheduler && !excluded, a.dont_block_wave);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn_at(&mut self, t: usize, route: usize, start: (Fp, Fp), step: u16, frag_start: Fp, wave_start: Fp, action_id: (usize, usize, usize), summoner: Option<Uid>) {
        self.spawn_at_with_options(t, route, start, step, frag_start, wave_start, action_id, summoner, None, false);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn_at_with_options(&mut self, t: usize, route: usize, start: (Fp, Fp), step: u16, frag_start: Fp, wave_start: Fp, action_id: (usize, usize, usize), summoner: Option<Uid>, runtime_options: Option<(bool, bool)>, apply_route_random: bool) {
        let side = {
            // Enemy.options.unharmful of this spawn (TeamSideEnemy._SetSideData reads it).
            let unharmful = runtime_options.map(|o| o.0).unwrap_or_else(|| summoner.is_none() && self.level.waves.get(action_id.0)
                .and_then(|w| w.fragments.get(action_id.1)).and_then(|f| f.actions.get(action_id.2))
                .is_some_and(|a| a.unharmful_and_always_count_as_killed));
            if let Some(ep) = self.custom_profiles.enemy(&self.level.enemies[t].prefab) {
                ep.side()
            } else {
                match crate::enemy_side::native_enemy_side_for_spawn(&self.level.enemies[t].prefab, unharmful) {
                    Ok(Some(side)) => side,
                    Ok(None) => {
                        if !self.enemy_refusals_done[t] {
                            let p = self.level.enemies[t].prefab.clone();
                            self.refuse(Mech::Component, format!("{p}: [STUB 0x06012a5f] Enemy.get_sideTypeIndex unavailable (prefab not extracted or class override); spawn refused"));
                        }
                        return;
                    }
                    Err(why) => { self.refuse(Mech::Component, why); return; }
                }
            }
        };
        if let Err(why)=self.level.enemies[t].root_geometry.clone(){
            self.refuse(Mech::Component,format!("PhysicsRange target geometry: {why}; spawn refused"));return;
        }
        let mut start = start;
        let mut cursor_offset = None;
        // Route.GetSpawnOffset still consumes RandomVector2(0,0) with an
        // opaque/default-disabled stream. Its proven identity must not skip
        // the birth's two logical Samples or the actual fixed cursor offset.
        let zero_route_range = self.level.routes.get(route).and_then(Option::as_ref)
            .is_some_and(|r| r.spawn_random_range == (Fp::ZERO, Fp::ZERO));
        let use_map_random = true;
        {
            let Some(r) = self.level.routes.get(route).and_then(Option::as_ref) else {
                self.refuse(Mech::Component, format!("Route.GetSpawnOffset missing route {route}"));
                return;
            };
            let fixed = r.spawn_offset;
            let range = (r.spawn_random_range.0.as_f32(), r.spawn_random_range.1.as_f32());
            // PC rule-spec 02-01 hook trace (P3 tb11): every spawn runs
            // Route.GetSpawnOffset twice (two RandomVector2 calls on
            // Map.random); the enemy is placed with the second result.
            if self.map_random_offset(range).is_none() { return; }
            let Some(sample) = self.map_random_offset(range) else { return };
            // Route.GetSpawnOffset returns a Unity Vector2: add in binary32
            // before crossing the FP entity-position boundary.
            let total = (Fp::from_f32(fixed.0.as_f32()+sample.0.as_f32()),
                         Fp::from_f32(fixed.1.as_f32()+sample.1.as_f32()));
            if apply_route_random {
                // The default-off zero identity adds no displacement to the
                // already compiled fixed start; preserve its existing bridge.
                start = (start.0 + total.0 - fixed.0, start.1 + total.1 - fixed.1);
            }
            cursor_offset = Some(crate::steering::V2 { x: -total.0.as_f32(), y: -total.1.as_f32() });
        }
        let tpl = self.level.enemies[t].clone();
        if !tpl.block_volume_known {
            self.refuse(Mech::Component, format!("{}: [STUB 0x06012a44] Enemy._blockVolume not extracted; spawn refused",tpl.key));
            return;
        }
        if !self.enemy_refusals_done[t] {
            self.enemy_refusals_done[t] = true;
            for k in &tpl.talent_refused {
                self.refuse(Mech::EnemyTalent, format!("{}:{k}", tpl.key));
            }
            for k in &tpl.skill_refused {
                self.refuse(Mech::EnemySkill, format!("{}:{k}", tpl.key));
            }
            for k in &tpl.comp.refused {
                self.refuse(Mech::Component, format!("{}:{k}", tpl.key));
            }
            // C12-E: state-machine slots that cannot be compiled.
            {
                for d in self.sm_refusals(t) {
                    self.refuse(Mech::EnemyStateMachine, d);
                }
            }
            {}
            if tpl.motion != 0 && !(tpl.motion == 1) {
                self.refuse(Mech::FlyingMotion, format!("{} motion {}", tpl.key, tpl.motion));
            }
        }
        if !self.plan_refusals_done[route] {
            self.plan_refusals_done[route] = true;
            let rs = self.plans[route].as_ref().map(|p| p.refusals.clone()).unwrap_or_default();
            for (m, d) in rs {
                self.refuse(m, format!("route {route}: {d}"));
            }
        }
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = tpl.max_hp;
        raw[Attr::Atk.idx()] = tpl.atk;
        raw[Attr::Def.idx()] = tpl.def;
        raw[Attr::MagicResistance.idx()] = tpl.res;
        raw[Attr::AttackSpeed.idx()] = tpl.attack_speed;
        raw[Attr::BaseAttackTime.idx()] = tpl.base_attack_time;
        raw[Attr::MoveSpeed.idx()] = tpl.move_speed;
        // Review round 1: the BlockCnt attribute is the enemy's own blockCnt
        // (AttributesData), not its block volume (`block_cost`).
        raw[Attr::BlockCnt.idx()] = Fp::from_int(tpl.block_cnt);
        raw[Attr::TauntLevel.idx()] = tpl.taunt_level;
        raw[Attr::MassLevel.idx()] = Fp::from_int(tpl.mass_level);
        // AttributesData.ctor: natural SP rate and ratio start at 1.
        { raw[Attr::SpRecoveryPerSec.idx()] = Fp::ONE; }
        raw[Attr::SpRecoverRatio.idx()] = Fp::ONE;
        // AttributesData ctor L348-354: slowDown(+2e0)=1.
        raw[Attr::SlowDown.idx()] = Fp::ONE;
        { raw[Attr::HpRecoveryPerSec.idx()] = tpl.hp_recovery; }
        // AttributesData.ctor 1, then any roguelike EAttributeAdd fold.
        raw[Attr::OneMinusStatusResistance.idx()] = tpl.one_minus_status_resistance;
        let attrs = AttrSet::from_prepared_raw(raw);
        let stats = crate::world::Stats::from_attrs(&attrs);
        // Enemy.Init places spawn position + offset through
        // VisualObject.SetPosition: 4-decimal rounding (V2::deterministic).
        let start = {
            let p = crate::steering::V2 { x: start.0.to_f64() as f32, y: start.1.to_f64() as f32 }.deterministic();
            (Fp::from_f32(p.x), Fp::from_f32(p.y))
        };
        let uid = self.world.spawn_unborn(side, t as u16, start, attrs);
        self.world.unit_meta[uid as usize].native_kind = "Enemy";
        self.world.unit_meta[uid as usize].id = tpl.key.clone();
        self.world.unit_meta[uid as usize].filter_tags = tpl.filter_tags.clone();
        self.world.unit_meta[uid as usize].created_time = self.play_time;
        self.buffs.ensure_owner(uid);
        // C26 (`1`): a summoned enemy carries its hostUid before
        // its talents attach (the token's ON_BUFF_START IsSummonerAlive reads
        // it); C23 wrote it after the spawn.
        if summoner.is_some() {
            self.world.host[uid as usize] = summoner;
        }
        let interval = attack_interval(attrs.get(Attr::BaseAttackTime), attrs.get(Attr::AttackSpeed));
        let u = uid as usize;
        self.world.attack[u] = Some(Attack {
            timer: crate::world::PeriodicTimer::new_ready(interval),
            damage_type: tpl.attack_dtype,
            penetrate_ratio: Fp::ZERO,
            penetrate_fixed: Fp::ZERO,
        });
        let speed = attrs.get(Attr::MoveSpeed).mul(self.level.options.move_multiplier).mul(self.dt);
        self.world.mover[u] = Some(Mover { plan: route as u16, step, wait_until: None, speed_per_tick: speed, fragment_start: frag_start, wave_start });
        // C6: ground enemies move through their root MoveController
        // (steering.rs); a prefab without one, or (S23) without its
        // m_footOffset in data/enemy_foot_offsets.json, keeps the C1 path
        // walk and records the refusal.
        if tpl.motion == 0 {
            if let Some(ep) = self.custom_profiles.enemy(&tpl.prefab) {
                let p = crate::steering::V2 { x: start.0.to_f64() as f32, y: start.1.to_f64() as f32 }.deterministic();
                self.world.steer[u] = Some(crate::steering::MoveState::reset(p, ep.move_controller()));
            } else {
                match crate::prefab::get().enemy(&tpl.prefab).and_then(|p| p.move_controller(&tpl.prefab)) {
                    Some(Ok(f)) => {
                        let p = crate::steering::V2 { x: start.0.to_f64() as f32, y: start.1.to_f64() as f32 }.deterministic();
                        let mut st = crate::steering::MoveState::reset(p, f);
                        st.sep = crate::prefab::get().enemy(&tpl.prefab).and_then(|p| p.separation(&tpl.prefab));
                        self.world.steer[u] = Some(st);
                    }
                    Some(Err(why)) => self.refuse(Mech::Steering, format!("{}: {why}", tpl.key)),
                    None => self.refuse(Mech::Steering, format!("{}: no root MoveController", tpl.key)),
                }
            }
        }
        self.world.enemy[u] = Some(EnemyComp {
            template: t as u16,
            block_cost: tpl.block_cost,
            apply_way: tpl.apply_way,
            range_radius: tpl.range_radius,
            life_point_reduce: tpl.life_point_reduce,
            flying: tpl.motion != 0,
            unblockable: tpl.unblockable,
            unharmful: runtime_options.is_some_and(|o| o.0),
            always_count_as_killed: runtime_options.is_some_and(|o| o.1),
        });
        let path_motion = self.level.routes[route].as_ref().map(|r| r.motion_mode as i32).unwrap_or(tpl.motion as i32);
        self.init_motion(uid, path_motion);
        {
            self.world.enemy[u].as_mut().unwrap().flying = path_motion == 1;
        }
        let facing_dir = if let Some(native) = self.plans[route].as_ref().and_then(|p| p.native.as_ref()) {
            let p = crate::steering::V2 { x: start.0.as_f32(), y: start.1.as_f32() };
            let locator = cursor_offset.map(|off| crate::steering::V2 { x:p.x+off.x,y:p.y+off.y }).unwrap_or(p);
            let mut cursor = crate::route::CursorState::new(self.level.width, self.level.height, locator);
            cursor.locator_offset = cursor_offset;
            let d = native.direction(step as usize, p, &mut cursor);
            self.world.native_cursor[u] = Some(cursor);
            (d.x, d.y)
        } else {
            self.plans[route].as_ref().and_then(|p| p.steps.get(step as usize)).map(|s| match *s {
                crate::route::Step::MoveTo { x, y, .. } => ((x-start.0).as_f32(), (y-start.1).as_f32()),
                _ => (0.0, 0.0),
            }).unwrap_or((0.0, 0.0))
        };
        self.init_native_facing(uid, facing_dir);
        // C21 (`8`): SpController.Reset -- initSp.
        self.enemy_sp_init(uid);
        // Initial facing: toward the first move target (假设： right when
        // the first step is vertical) (backend `EnemyFacing`).
        let first_x = self.plans[route].as_ref().and_then(|p| {
            p.steps[(step as usize).min(p.steps.len())..].iter().find_map(|s| if let crate::route::Step::MoveTo { x, .. } = s { Some(*x) } else { None })
        });
        if let Some(x) = first_x {
            if x < start.0 {
                self.world.facing[u] = -1;
            }
        }
        self.live_enemies.push(uid);
        if runtime_options.is_some() { self.sched.unmanaged.push(uid); }
        else { self.sched.wave_live += 1; }
        self.spawned += 1;
        let r = self.world.uref(uid);
        let hp = stats.max_hp;
        self.emit(Kind::Spawn, Some(r), None, || Payload::Spawn { route, x: start.0, y: start.1, hp, action: action_id, attrs, summoner });
        if let Err(reason)=self.publish_unit_unity_created(uid) {self.unit_unity_creation_error(reason);return;}
        self.small_a_enemy_spawn(uid,route);
        self.comp_init_before_born(uid);
        self.owner_born_event(uid);
        self.talent_on_spawn(uid);
        // Blackboard ctor starts isHanging=false; initial BORN -> MOVE
        // sets it when the serialized Enemy._idleWhenBorn flag is true
        // (MoveState.OnEnter ). Unknown assets stay unavailable.
        {
            if let Some(idle) = crate::enemy_sm::idle_when_born(&tpl.prefab) { self.world.motion[u].is_hanging = idle; }
        }
        self.comp_attach_common_born(uid);
        self.tile_sync_unit(uid);
        self.relic_on_born(uid);
        self.owner_post_born_event(uid);
    }
}

/// `BattleFormula.CalculateAttackInterval` arithmetic:
/// `baseAttackTime / (Clamp(attackSpeed, min, max) / divisor)`, statics
///  L47-65 / L45-53: FP min10/max600, divisor
/// FP(Single100). Both divisions remain FP seconds; no frame rounding.
/// TSMath.Clamp L30-44 caps max first, then raises to min.
/// FP L107-115 rounds each division before the next operation.
pub fn attack_interval(base_attack_time: Fp, attack_speed: Fp) -> Fp {
    use td_core::slots::{AttackTimingPolicy, RulePolicies};
    crate::slots::AK_RULES
        .attack()
        .compute_timing(base_attack_time, attack_speed, crate::battle::FIXED_DELTA_TIME)
        .interval
}

/// AsyncUtil.WaitForFixedSeconds(FP) 6900a0: FP division by the actual
/// controller delta, MathUtil.RoundToInt (ties to even), minimum one frame.
/// This is a coroutine wait, never an attack cooldown conversion.
pub fn attack_interval_frames(seconds: Fp) -> u32 {
    if seconds <= Fp::ZERO { return 0; }
    crate::g3f::round_fp_to_i32(seconds.div(crate::battle::FIXED_DELTA_TIME)).max(1) as u32
}

/// AsyncUtil.WaitForFixedSeconds(FP) d__5 (PC rule-spec): a cast's
/// pre-delay waits frameCnt = max(1, RoundToInt(seconds / deltaPlayTime))
/// frames, first stepped the frame after the cast, so the strike lands on
/// the (frameCnt + 1)-th tick. Returned as a count-down of whole frames
/// that the per-tick subtraction brings exactly to zero on that tick.
pub(crate) fn fixed_seconds_wait(seconds: Fp, dt: Fp) -> Fp {
    dt.mul(Fp::from_int((crate::g3f::round_fp_to_i32(seconds.div(dt)).max(1) + 1) as i64))
}

/// The count-down from a normal-attack cast to its strike, shared by the
/// enemy (P3 D1) and operator (P3 D9) casts.
/// `EasyToStartAbility.OnWaitForPreDelay` d__16 (PC rule-spec):
/// * `_waitForAttackEvent` -> WaitForNextEvent(19, m_cachedDuration): the
///   strike lands on the first tick whose clip time reaches the scaled
///   attack event, stepped from the frame after the cast: ceil(pre / dt)
///   frames, with no IsZero tolerance. PC tb10 (20261116-175624): fang's
///   event 0.4333 s x scale is 13.5-14 frames, cast 501, hit 515
///   (RoundToInt + 1 would give 516); hound 0.6 s (18.00001 frames), cast
///   506, hit 525 (the IsZero tolerance gave 524).
/// * otherwise WaitForFixedSeconds(m_preDelay) (`fixed_seconds_wait`).
/// Returned as whole frames, so the per-tick subtraction reaches zero
/// exactly on the strike tick.
pub(crate) fn cast_pre_delay_wait(pre: Fp, dt: Fp, wait_event: bool) -> Fp {
    if !wait_event { return fixed_seconds_wait(pre, dt); }
    let mut frames = crate::g3f::round_fp_to_i32(pre.div(dt)).max(1) as i64;
    if dt.mul(Fp::from_int(frames)) < pre { frames += 1; }
    dt.mul(Fp::from_int(frames))
}

/// Ability.OnTick 603ac0 -> PeriodicTimer.Update 1e4b250: subtract native
/// delta and clamp at zero. Do not re-round a running cooldown to frames.
pub fn attack_remaining_after_tick(remaining: Fp, dt: Fp) -> Fp {
    (remaining - dt).max(Fp::ZERO)
}

/// The existing cast-wait slot stores frameCnt * delta after its first
/// resume. This preserves AsyncUtil's integer frame counter, including a
/// terminal exact zero, without inventing an exact-1/30 clock.
pub(crate) fn fixed_wait_after_tick(remaining: Fp, dt: Fp) -> Fp {
    if remaining <= Fp::ZERO { return Fp::ZERO; }
    let frames = crate::g3f::round_fp_to_i32(remaining.div(dt)).max(1);
    dt.mul(Fp::from_int(frames - 1))
}

impl<S: Sink> Battle<S> {
    /// Native FSM reads readiness before the later ability timer update;
    /// finish callbacks read the same actual timer after that update.
    pub(crate) fn normal_attack_ready(&self, uid: Uid, combat: bool, _after_tick: bool) -> bool {
        if self.instant_damage_normal_attack_blocked(uid) { return false; }
        let u = uid as usize;
        let a = self.world.attack[u].expect("attack comp");
        let r = if combat { self.world.esm[u].combat_cd } else { a.timer.remaining };
        if combat {
            r <= Fp::ZERO || crate::enemy_sm::is_zero(r)
        } else { a.timer.is_ready() }
    }

    pub(crate) fn tick_normal_attack(&self, attack: &mut Attack) -> bool {
        {
            attack.timer.remaining = attack_remaining_after_tick(attack.timer.remaining, self.dt);
            attack.timer.is_ready()
        }
    }

    /// AsyncUtil.WaitForFixedSeconds(FP) uses an integer frame counter,
    /// independently of Ability's seconds cooldown timer.
    pub(crate) fn tick_normal_attack_wait(&self, seconds: Fp) -> Fp {
        {
            fixed_wait_after_tick(seconds, self.dt)
        }
    }
}
