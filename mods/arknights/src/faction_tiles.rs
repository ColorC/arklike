//! Gameplay state from PC rule-spec Act27SideBattleManager / Act27SideTileData.
//! Visual effects and resource lifetimes have no state here.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i32)]
pub enum TileSide { Ally = 0, Enemy = 1, None = 2 }

/// PeriodicTicker 1e4ac00/30/40/60: reaching zero stays ready until Reset.
/// In particular this is not a modulo clock, and negative periods never fire.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ticker { pub period: i32, pub remaining: i32 }
impl Ticker {
    fn new(period: i32, wait: bool) -> Self {
        Self { period, remaining: if wait { period } else { 0 } }
    }
    fn reset(&mut self) { self.remaining = self.period; }
    fn tick(&mut self) -> bool {
        if self.remaining > 0 { self.remaining -= 1; }
        self.remaining == 0
    }
}

#[derive(Clone, Debug)]
pub struct FactionTile {
    pub initial_side: TileSide,
    pub side: TileSide,
    /// Native cachedType is a single slot: later requests replace earlier ones.
    pub pending_side: TileSide,
    pub duration: Ticker,
    pub protection: Ticker,
    pub refresh: Ticker,
    pub ally_protected: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PaintPolicy {
    /// _IsTileSideChangeBlockedByRetainedEntity, evaluated by the manager.
    pub retained: bool,
    /// Protection gates enemy paint only in _IsGameCityDrawPaintMode.
    pub game_city_draw: bool,
}

impl FactionTile {
    /// Act27SideTileData::.ctor 7a2070. maxDuration is seconds, period is frames.
    /// CLR initializes cachedType to 0; tileSideType is explicitly set to 2.
    pub fn new(tick_periodic: i32, max_duration_seconds: i32) -> Self {
        Self { initial_side: TileSide::None, side: TileSide::None,
            pending_side: TileSide::Ally,
            duration: Ticker::new(max_duration_seconds.wrapping_mul(30), true),
            protection: Ticker::new(0, false), refresh: Ticker::new(tick_periodic, true),
            ally_protected: false }
    }

    /// StartAllyProtect 7a2020, ClearAllyProtect 7a1f80.
    pub fn start_ally_protect(&mut self, seconds: f32) {
        self.ally_protected = seconds > 0.0;
        if self.ally_protected { self.protection = Ticker::new((seconds * 30.0) as i32, true); }
    }
    pub fn clear_ally_protect(&mut self) { self.ally_protected = false; }
    pub fn reset_duration(&mut self) { self.duration.reset(); }
    pub fn reset_refresh(&mut self) { self.refresh.reset(); }

    fn blocked(&self, next: TileSide, policy: PaintPolicy) -> bool {
        policy.retained || (policy.game_city_draw && next == TileSide::Enemy
            && self.side == TileSide::Ally && self.ally_protected)
    }

    /// ToggleTileSideType 79e7b0. Return an immediate transition for caller effects.
    pub fn request(&mut self, next: TileSide, policy: PaintPolicy) -> Option<(TileSide, TileSide)> {
        if self.blocked(next, policy) { return None; }
        let change = if self.side == TileSide::None { self.commit(next, policy) }
            else { self.pending_side = next; None };
        self.duration.reset();
        change
    }

    /// Gameplay portion of DoToggleTileSideType 79c2a0. Manager applies Buffs
    /// before publishing this transition, and supplies city protection duration.
    fn commit(&mut self, next: TileSide, policy: PaintPolicy) -> Option<(TileSide, TileSide)> {
        if self.blocked(next, policy) { self.pending_side = self.side; return None; }
        let previous = self.side;
        self.side = next;
        self.pending_side = next;
        if policy.game_city_draw && next != TileSide::Ally { self.clear_ally_protect(); }
        Some((previous, next))
    }

    /// Act27SideTileData.OnTick 7a1fa0 followed by manager.OnTick 79ce40.
    /// Protection, expiration, then refresh; expiration overwrites pending paint.
    /// Separate from publication so managers can run synchronous Buff callbacks
    /// while side still has its previous value, then reset the native tickers.
    pub fn tick_due(&mut self) -> bool {
        if self.side == TileSide::None { return false; }
        if self.side == TileSide::Ally && self.ally_protected && self.protection.tick() {
            self.ally_protected = false;
        }
        if self.duration.tick() { self.pending_side = TileSide::None; }
        self.refresh.tick()
    }
    pub fn advance_frame(&mut self, policy: PaintPolicy) -> Option<(TileSide, TileSide)> {
        if !self.tick_due() { return None; }
        let change = if self.pending_side != self.side {
            let change = self.commit(self.pending_side, policy);
            self.reset_duration();
            change
        } else { None };
        self.reset_refresh();
        change
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    const NORMAL: PaintPolicy = PaintPolicy { retained: false, game_city_draw: false };

    #[test]
    fn native_initial_state_and_idle_clocks() {
        let mut tile = FactionTile::new(6, 60);
        assert_eq!(tile.initial_side, TileSide::None);
        assert_eq!(tile.side, TileSide::None);
        assert_eq!(tile.pending_side, TileSide::Ally);
        for _ in 0..100 { assert_eq!(tile.advance_frame(NORMAL), None); }
        assert_eq!(tile.duration.remaining, 1800);
        assert_eq!(tile.refresh.remaining, 6);
        assert!(!tile.ally_protected);
    }

    #[test]
    fn paint_is_immediate_from_none_then_commits_on_refresh() {
        let mut tile = FactionTile::new(6, 60);
        assert_eq!(tile.request(TileSide::Ally, NORMAL), Some((TileSide::None, TileSide::Ally)));
        tile.request(TileSide::Enemy, NORMAL);
        for _ in 0..5 { assert_eq!(tile.advance_frame(NORMAL), None); }
        assert_eq!(tile.side, TileSide::Ally);
        assert_eq!(tile.advance_frame(NORMAL), Some((TileSide::Ally, TileSide::Enemy)));
        assert_eq!(tile.duration.remaining, 1800);
        assert_eq!(tile.refresh.remaining, 6);
    }

    #[test]
    fn duration_expiration_precedes_pending_switch() {
        let mut tile = FactionTile::new(6, 1);
        tile.request(TileSide::Ally, NORMAL);
        for _ in 0..24 { tile.advance_frame(NORMAL); }
        tile.pending_side = TileSide::Enemy;
        for _ in 0..5 { assert_eq!(tile.advance_frame(NORMAL), None); }
        assert_eq!(tile.advance_frame(NORMAL), Some((TileSide::Ally, TileSide::None)));
    }

    #[test]
    fn protected_enemy_paint_is_blocked_only_in_draw_mode() {
        let draw = PaintPolicy { game_city_draw: true, ..NORMAL };
        let mut tile = FactionTile::new(6, 60);
        tile.request(TileSide::Ally, draw);
        tile.start_ally_protect(0.2);
        tile.request(TileSide::Enemy, draw);
        assert_eq!(tile.pending_side, TileSide::Ally);
        for _ in 0..6 { tile.advance_frame(draw); }
        assert!(!tile.ally_protected);
        tile.request(TileSide::Enemy, draw);
        for _ in 0..6 { tile.advance_frame(draw); }
        assert_eq!(tile.side, TileSide::Enemy);
        tile.request(TileSide::Ally, NORMAL);
        for _ in 0..6 { tile.advance_frame(NORMAL); }
        tile.start_ally_protect(1.0);
        tile.request(TileSide::Enemy, NORMAL);
        for _ in 0..6 { tile.advance_frame(NORMAL); }
        assert_eq!(tile.side, TileSide::Enemy);
    }

    #[test]
    fn pending_is_last_writer_and_retention_rechecks_at_commit() {
        let mut tile = FactionTile::new(2, 60);
        tile.request(TileSide::Ally, NORMAL);
        tile.request(TileSide::Enemy, NORMAL);
        tile.request(TileSide::Ally, NORMAL);
        for _ in 0..2 { assert_eq!(tile.advance_frame(NORMAL), None); }
        tile.request(TileSide::Enemy, NORMAL);
        let retained = PaintPolicy { retained: true, ..NORMAL };
        for _ in 0..2 { assert_eq!(tile.advance_frame(retained), None); }
        assert_eq!(tile.side, TileSide::Ally);
        assert_eq!(tile.pending_side, TileSide::Ally);
        assert_eq!(tile.duration.remaining, 1800);
    }
}
