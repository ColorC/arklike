//! A6 g9g runtime of a predefined Unit._commonAbilities
//! RangedAttackWithExtraActions (compile side: predefined_ranged_extra.rs).
//!
//! * Nodes.TriggerAbility.Execute 1206180 -> Entity.TryFindFirstAttachedAbility
//!   72fda0 (Ability.get_searchName 605b90) -> `_castDirectly` false ->
//!   virtual hook AbilityStandard.CastToTarget 5fbe40.
//! * CastToTarget 5fbe40: null target -> `get_allowNoTarget` (slot 18; 0
//!   here); null target && `_selectTargetSource == 1` -> owner. Non-null:
//!   `get_isReady` (slot 19, Ability 605590: attached && castable &&
//!   isCooledDown && !isAffecting) && `_CheckGameObjectActiveBeforeCast`
//!   6011c0; `_selectTargetTiming` 0 -> UpdateTargets; cooldown
//!   PeriodicTimer.Reset(true); StartCastingInternal; StartBattleCoroutine(
//!   _DoCast).
//! * `<_DoCast>d__86.MoveNext` 6113b0: state0 OnEvent(2) + preDelay wait
//!   (`_preDelay` 0 -> one yielded frame, wait_frames); state1 spell ->
//!   RangedAttack.OnCastOnTarget f6a9b0 (FixedPosition projectile); then the
//!   post-delay wait (period = cooldown for timeMode 2) -> finish.
//! * The projectile stops on its first OnTick (lifetime IMMEDIATELY) and runs
//!   ON_HIT_TILE on every tile its TileSelector keeps (see compile module).
use crate::battle::Battle;
use crate::data::Cell;
use crate::event::Sink;
use crate::fp::Fp;
use crate::systems::nodes::Ctx;
use crate::world::Uid;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
struct State {
    /// Ability.isCooledDown: PeriodicTimer reset at the cast (5fbe40).
    ready_at: Fp,
    /// Ability.isAffecting: from the cast until _DoCast finishes.
    affecting_until: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage { Spell, Stop }

#[derive(Clone, Copy, Debug)]
struct Pending { frame: u32, owner: Uid, plan: usize, stage: Stage }

#[derive(Default, Debug)]
pub(crate) struct Runtime {
    states: BTreeMap<(Uid, usize), State>,
    pending: Vec<Pending>,
    /// Test/evidence counter: projectile stops that ran ON_HIT_TILE.
    pub(crate) stops: u32,
}

impl<S: Sink> Battle<S> {
    fn ranged_extra_plans(&self, owner: Uid) -> Option<&Vec<std::sync::Arc<crate::predefined_ranged_extra::Plan>>> {
        let t = self.world.op.get(owner as usize)?.as_ref()?.template as usize;
        self.ops.get(t).map(|t| &t.predefined_ranged_extra).filter(|v| !v.is_empty())
    }

    /// TriggerAbility -> CastToTarget for a predefined RangedExtra common
    /// ability. None: the owner has no such ability of this name.
    pub(crate) fn predefined_ranged_extra_trigger(&mut self, owner: Uid, name: &str, input: Option<Uid>) -> Option<bool> {
        let index = self.ranged_extra_plans(owner)?.iter().position(|p| p.search_name == name)?;
        // 5fbe40: allowNoTarget is 0 by admission; a null target with
        // `_selectTargetSource == 1` becomes the owner.
        let target = input.unwrap_or(owner);
        if !self.world.alive.get(target as usize).copied().unwrap_or(false) && input.is_some() {
            // A non-null but dead Entity is still non-null for the null test;
            // the SelfSelector UpdateTargets then has no valid owner (猜想).
            return Some(false);
        }
        // get_isReady 605590. attached && castable: a live predefined unit
        // keeps its common abilities attached (猜想, SPEC); cooled down and
        // not affecting are this ability's own state.
        if !self.world.alive[owner as usize] { return Some(false); }
        let frame = self.frame;
        let now = self.play_time;
        let state = self.predefined_ranged_extra.states.get(&(owner, index)).copied();
        if let Some(s) = state {
            if s.affecting_until.is_some_and(|f| frame < f) || now < s.ready_at { return Some(false); }
        }
        let plan = self.ranged_extra_plans(owner)?[index].clone();
        let dt = self.dt.as_f32();
        // Post-delay: timeMode 2, no clip -> duration = cooldown (Plan::times
        // 1..=3 branch); preDelay 0 -> one frame (wait_frames ).
        let pre = match crate::common_ability::wait_frames(Fp::ZERO, dt) { Ok(n) => n, Err(e) => { self.refuse(crate::backend::Mech::CastEventPath, format!("{}: {e}", plan.path)); return Some(false); } };
        let post = match crate::common_ability::wait_frames(Fp::from_f32(plan.cooldown), dt) { Ok(n) => n, Err(e) => { self.refuse(crate::backend::Mech::CastEventPath, format!("{}: {e}", plan.path)); return Some(false); } };
        self.predefined_ranged_extra.states.insert((owner, index), State {
            ready_at: now + Fp::from_f32(plan.cooldown),
            affecting_until: Some(frame + pre + post),
        });
        self.predefined_ranged_extra.pending.push(Pending { frame: frame + pre, owner, plan: index, stage: Stage::Spell });
        Some(true)
    }

    /// Scheduler hook: spell (projectile creation) then projectile stop.
    pub(crate) fn tick_predefined_ranged_extra(&mut self) {
        if self.predefined_ranged_extra.pending.is_empty() { return; }
        let frame = self.frame;
        let (due, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.predefined_ranged_extra.pending)
            .into_iter().partition(|p| p.frame <= frame);
        self.predefined_ranged_extra.pending = rest;
        for p in due {
            match p.stage {
                Stage::Spell => {
                    // A dead owner's abilities are detached and its battle
                    // coroutines stopped before the spell (猜想, SPEC).
                    if !self.world.alive[p.owner as usize] { continue; }
                    // RangedAttack.OnCastOnTarget f6a9b0 creates the
                    // projectile; its first OnTick is the next frame (猜想).
                    self.predefined_ranged_extra.pending.push(Pending { frame: frame + 1, stage: Stage::Stop, ..p });
                }
                Stage::Stop => {
                    let Some(plan) = self.ranged_extra_plans(p.owner).and_then(|v| v.get(p.plan)).cloned() else {
                        self.refuse(crate::backend::Mech::Component, "RangedExtra projectile lost its ability plan".into());
                        continue;
                    };
                    if let Err(e) = self.predefined_ranged_extra_projectile_stop(p.owner, &plan) {
                        self.refuse(crate::backend::Mech::Component, format!("{}: {e}", plan.path));
                    }
                }
            }
        }
    }

    /// Projectile stop: OnProjectileStop df18e0 -> DoSelectTargetToHit
    /// dfc660 -> GlobalRange.FindTiles 9fcb20 + ValidateTile a4cec0 +
    /// OnPostFilter a4bba0 -> RunActions(ON_HIT_TILE, tile) 9193f0/9213a0.
    pub(crate) fn predefined_ranged_extra_projectile_stop(&mut self, owner: Uid, plan: &crate::predefined_ranged_extra::Plan) -> Result<usize, String> {
        let ops = match plan.events.get(crate::predefined_ranged_extra::ON_HIT_TILE).ok_or("ON_HIT_TILE list missing")? {
            crate::predefined_ranged_extra::Event::Empty => std::sync::Arc::new(Vec::new()),
            crate::predefined_ranged_extra::Event::Ops(ops) => ops.clone(),
            crate::predefined_ranged_extra::Event::Base(why) => return Err(why.clone()),
        };
        let owner_valid = self.unit_is_valid(owner)?;
        let mut tiles = Vec::new();
        for row in 0..self.level.height {
            for col in 0..self.level.width {
                let cell = Cell { row, col };
                let index = (row * self.level.width + col) as usize;
                // a4cec0: owner valid && !_ignoreHitRange -> Entity.IsTargetInHitRange
                // (HitRangeManager providers of the owner; none -> true).
                if owner_valid && !plan.projectile.ignore_hit_range
                    && !self.act41_source_hit_range(&self.world.hit_ranges, owner, crate::act41_environment::HitTarget::Tile(index))? { continue; }
                let tile = self.level.tile(cell).ok_or("GlobalRange Map tile missing")?;
                if plan.projectile.filter.verify(tile) { tiles.push(cell); }
            }
        }
        // a4bba0: no blacklist/root/filter/sort branch is admitted; m_maxTileNum
        // = 256 (Reset a4c0e0, `_limitTargetNum` 0). Above it the shuffle
        // draws BattleRandom (unhosted here).
        if tiles.len() > 256 {
            return Err("TileSelector _alwaysRandomInTheEnd shrink BattleRandom Host missing".into());
        }
        for &cell in &tiles {
            // 9213a0 ChangeGuard: projectile, source = projectile source
            // (the owner), tile, mainTarget = trace target (null).
            let cx = Ctx { source: Some(owner), tile: Some(cell), projectile: Some((Some(owner), None)), ..Default::default() };
            self.run_list(&cx, &ops);
        }
        self.predefined_ranged_extra.stops += 1;
        Ok(tiles.len())
    }
}
