//! K2: the scheduler as the native coroutines run it (`1`).
//!
//! The C1-K1 scheduler (`scheduler.rs`) precomputes an absolute time per
//! action and fires it when the play time reaches it. The client does not:
//! `Scheduler._DoSchedule` (d__117) yields `_DealWave` (d__121) per wave,
//! which yields `DefaultWaveHandler.WaitForPredelay` (d__19), `_DealFragment`
//! (d__122) per fragment and the wave-end waits; `_DealFragment` builds the
//! action queue (`_DealAction` ), sorts it and yields
//! `DefaultWaveHandler.ExecuteActionQueue` (d__21 ). The queue
//! walks its items with *relative* waits and every executed item yields once
//! more inside its executor, which is where the device's "every spawn pushes
//! the later ones one frame" comes from.
//!
//! The coroutine driver (`CoroutineSimulator.RuntimeHandler.MoveNext`
//! , one call per `SimulateTick` ) keeps a stack of
//! (firstTouch, IEnumerator): a routine that yields an IEnumerator pushes it
//! and runs it in the same tick; a routine that yields anything else ends the
//! tick; a routine that finishes resumes its parent in the same tick unless
//! it finished on its very first MoveNext. With the bodies below that gives,
//! per tick `F` (all read, see the K2 report):
//!
//! * `AsyncUtil.WaitForFixedSeconds(float)` d__0: `n =
//!   Math.Round(t / deltaPlayTime)` (to even), `n < 2 -> 1`; it yields the
//!   frame token at `F`, `F+1`,... and returns false at `F + n`, where the
//!   caller continues.
//! * `WaitWhileFixed` d__4 yields at `F` without testing; the
//!   predicate is first tested at `F+1`. `WaitWhileForFixedSeconds` d__1
//!   : same, and stops after `n` tests.
//! * `_DoSpawn` d__126, `_DoPreviewCursor` d__145,
//!   `_DoActivatePredefined` d__152, `_DoDisplayEnemyInfo` d__151 act in
//!   their state 0 and yield the frame token once: one frame per executed
//!   item.
//! * `ExecuteActionQueue`: `last = 0`; per item `if (last < t) yield
//!   WaitForFixedSeconds(t - last)`; `m_skipCurrentWave` ends it; event 0x34;
//!   `isValid` items yield their executor; `last = t`.
//! * `_DealFragment`: `m_fragmentStartTime = playTime + preDelay`,
//!   `m_blockCounter = 0`, `_DealAction(preDelay, a)` for every
//!   `CheckActionEnabled` (hiddenGroup null or enabled) action, sort, yield
//!   the queue (when not empty), then `WaitWhileFixed(m_blockCounter > 0)`.
//! * `_DealWave` (rule-spec; rule-spec body does not spec):
//!   `m_waveStartTime = playTime`, `WaitForPredelay` (= WaitForFixedSeconds
//!   (wave.preDelay)), the fragments, then `WaitWhileForFixedSeconds
//!   (maxTimeWaitingForNextWave, _CheckWaveNotFinish)` when there is a next
//!   wave and the cap is set, else `WaitWhileFixed(_CheckWaveNotFinish)`;
//!   then `m_managedWaveEnemies.Clear`, `WaitForPostDelay` (=
//!   WaitForFixedSeconds(wave.postDelay)). `_DoSchedule` (rule-spec) calls the
//!   next `_DealWave` in the same tick.
//! * `_DealAction`: time = `action.preDelay + fragment.preDelay` (float);
//!   SPAWN: minus `EnemyItem.delayToBorn`, floored at 0, `count` items at
//!   `time + interval * k`; PREVIEW_CURSOR (1): count 2, interval 0.3;
//!   other types: one item. SPAWN with `autoPreviewRoute` adds a PREVIEW
//!   (2 items, 0.3 apart) at `time - 3`, with `autoDisplayEnemyInfo` a
//!   DISPLAY_ENEMY_INFO (5) item at `time`; `blockFragment` adds `count` to
//!   `m_blockCounter`.
//!
//! Read in K3 (`m1-calib-k3-report.md` 2): the queue comparer
//! `<>c.<_DealFragment>b__122_0` is `lhs.timeOffset.CompareTo(
//! rhs.timeOffset)` (`Single.CompareTo`); `_OnActionExecuted`
//! takes one off `m_blockCounter` for a `blockFragment` action, called by
//! `_DoSpawn` in the tick it spawns; `_CheckWaveNotFinish` is
//! `m_managedWaveEnemies.Count > 0` (M1's `wave_live`) passed through the
//! game mode's `TryHookCheckWaveNotFinish`, which `RoguelikeGameMode` does
//! not override (`DefaultGameMode` returns false: the base value
//! stands). K3 also replaces two K2 assumptions below: the random groups /
//! packs are the preprocessor's (systems/random_k3.rs) and the actions it
//! removed are not queued (`4`; hidden-group actions that are
//! off are not queued either, `_DealFragment` d__122 queues
//! `CheckActionEnabled` actions only). The queue sort (A6, PC rule-spec
//! read) is `LegacySortUtil.LegacySort` (`legacy_qsort`), not a
//! .NET `ArraySortHelper` path: device-backed by S2-3 (72/72 spawn sides)
//! and the two 1-1 records.
//!
//! 假设： `SchedulerDriver.OnGameStart` starts the
//! coroutine and its first MoveNext (wave 0 state 0, the predelay wait) runs
//! before battle frame 1, so a zero predelay ends on frame 1; the queue holds
//! every enabled action (hidden group on), random-group losers and
//! empty-key picks included, with `isValid` false: they keep their wait but
//! run no executor and take no frame (the 1-1 device creation order of 14
//! same-time liprr is only reproduced with all 20 actions of the fragment in
//! one introsort); preview / display companions are made for every queued
//! SPAWN (`ActionData` ctor sets isValid = 1, the companions copy
//! nothing else); after the last wave's post delay the scheduler counts as
//! done (the game-mode hook and final wait of `_DoSchedule` are not
//! modelled). A non-zero `Enemy._delayToBorn` reduces the queue time as the
//! native does and (K3, `32`) holds the enemy in BornState for
//! it; switched back the born wait is refused as `EnemyBornDelay`. With
//! `k3` switched back: every enabled action is
//! queued (hidden-group actions that are off, random-group losers and
//! empty-key picks with `isValid` false: they keep their wait but run no
//! executor and take no frame), the random groups are drawn on the battle
//! stream, packs are refused (`RandomSpawnGroupPack`), and the sort is
//! `IntrospectiveSort` (`introsort`, not stable above 16 items).

use crate::backend::Mech;
use crate::battle::Battle;
use crate::event::Sink;
use crate::fp::Fp;
use crate::world::Uid;

use super::scheduler::Entry;

/// What a queue item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum K2Kind {
    /// The level action itself (its own `actionType`).
    Action,
    /// The PREVIEW_CURSOR companion of an `autoPreviewRoute` SPAWN.
    Preview,
    /// The DISPLAY_ENEMY_INFO companion of an `autoDisplayEnemyInfo` SPAWN.
    DisplayInfo,
}

/// `Scheduler.ActionItem`: the action and its queue time (`timeOffset`).
#[derive(Clone, Copy, Debug)]
pub struct K2Item {
    pub t: f32,
    pub action: usize,
    pub k: i64,
    pub kind: K2Kind,
    /// `ActionData.isValid` (see `k2_begin_fragment`): an invalid item keeps
    /// its wait but runs no executor.
    pub valid: bool,
}

#[derive(Clone, Debug)]
pub enum K2State {
    /// `_DealWave(wave)` state 0 runs this tick.
    WaveStart(usize),
    /// `WaitForPredelay` until the tick it returns.
    PreWait { wave: usize, until: u32 },
    /// `ExecuteActionQueue` of (wave, frag).
    Queue { wave: usize, frag: usize, items: Vec<K2Item>, i: usize, last: f32, wait_until: Option<u32>, hold_until: u32 },
    /// `_DealFragment`'s `WaitWhileFixed(m_blockCounter > 0)`.
    BlockWait { wave: usize, frag: usize, eval_from: u32 },
    /// `_DealWave`'s `WaitWhile[ForFixedSeconds](_CheckWaveNotFinish)`.
    WaveWait { wave: usize, eval_from: u32, cap_until: Option<u32> },
    /// `WaitForPostDelay`.
    PostWait { wave: usize, until: u32 },
    Done,
}

#[derive(Clone, Debug)]
pub struct K2Sched {
    pub state: K2State,
    /// `m_blockCounter`.
    pub block_counter: i64,
    /// `m_waveStartTime` / `m_fragmentStartTime`.
    pub wave_start: Fp,
    pub frag_start: Fp,
}

impl K2Sched {
    pub fn new() -> Self {
        K2Sched { state: K2State::WaveStart(0), block_counter: 0, wave_start: Fp::ZERO, frag_start: Fp::ZERO }
    }
}

impl Default for K2Sched {
    fn default() -> Self {
        Self::new()
    }
}

/// `AsyncUtil.<WaitForFixedSeconds>d__0` frame count: `(int)Math.Round(t /
/// deltaPlayTime)` (float division, then to-even rounding), at least 1.
pub fn wait_frames(t: f32, dt: f32) -> u32 {
    let x = (t / dt) as f64;
    let r = x.round_ties_even();
    let n = if r.is_finite() && r < i32::MAX as f64 && r > i32::MIN as f64 { r as i64 } else { i32::MIN as i64 };
    if n < 2 {
        1
    } else {
        n as u32
    }
}

/// .NET `ArraySortHelper<T>.IntrospectiveSort` with a `Comparison<T>`
/// (reference source: insertion sort at <= 16, median-of-three quicksort,
/// heapsort past depth `2 * FloorLog2(n)`).
pub fn introsort<T: Copy>(a: &mut [T], cmp: &dyn Fn(&T, &T) -> i32) {
    let n = a.len();
    if n < 2 {
        return;
    }
    let mut lg = 0;
    let mut m = n;
    while m >= 1 {
        lg += 1;
        m /= 2;
    }
    intro(a, 0, n as isize - 1, 2 * lg, cmp);
}

/// A6: the scheduler queue sort as the client runs it (PC rule-spec, read
/// from the instructions). `_DealFragment` d__124  and
/// `_DealBranchPhase` d__125  call
/// `LegacySortUtil.LegacySort<ActionItem>(List<T>, Comparison<T>)`
/// -> `_LegacyArraySort(IList<T>, int count, Comparison<T>)`
/// (, nothing to do below 2 items) -> `qsort(IList<T>, 0,
/// count - 1, Comparison<T>)`: the old Mono `Array.qsort`.
/// The pivot is copied from the middle once (no median-of-three, no
/// insertion sort, no depth limit); Hoare walls with `low < high0` /
/// `high > low0` guards; swap when `low <= high` (also `low == high`);
/// then recurse on `[low0, high]` and loop on `[low, high0]`.
/// Device-backed: level_sub_02-03 (S2-3-a / -b, 72/72 same-time spawn
/// sides, `depth_limited_quicksort` 46/72) and the two 1-1 liprr orders.
pub fn legacy_qsort<T: Copy>(a: &mut [T], cmp: &dyn Fn(&T, &T) -> i32) {
    if a.len() < 2 {
        return;
    }
    lqs(a, 0, a.len() as isize - 1, cmp);
}

fn lqs<T: Copy>(a: &mut [T], mut low0: isize, high0: isize, cmp: &dyn Fn(&T, &T) -> i32) {
    while low0 < high0 {
        let mut low = low0;
        let mut high = high0;
        let pivot = a[(low0 + (high0 - low0) / 2) as usize];
        loop {
            while low < high0 && cmp(&a[low as usize], &pivot) < 0 {
                low += 1;
            }
            while high > low0 && cmp(&pivot, &a[high as usize]) < 0 {
                high -= 1;
            }
            if low > high {
                break;
            }
            a.swap(low as usize, high as usize);
            low += 1;
            high -= 1;
        }
        if low0 < high {
            lqs(a, low0, high, cmp);
        }
        low0 = low;
    }
}

/// K3 (`8`):.NET `ArraySortHelper<T>.DepthLimitedQuickSort`
/// (superseded for the scheduler queue by `legacy_qsort`, A6)
/// with a `Comparison<T>` (reference source, the pre-4.5 path of
/// `ArraySortHelper<T>.Sort` taken when `BinaryCompatibility.
/// TargetsAtLeast_Desktop_V4_5` is false): median-of-three Hoare partition
/// at every size, heapsort when the depth limit (`QuickSortDepthThreshold`
/// 32) runs out. Device-backed: the two 1-1 records' creation order of 14
/// same-time liprr (`m1-calib-k3-report.md` 3) is reproduced, each by
/// exactly one of the 32 draws, with the preprocessor's survivors only.
pub fn depth_limited_quicksort<T: Copy>(a: &mut [T], cmp: &dyn Fn(&T, &T) -> i32) {
    if a.len() < 2 {
        return;
    }
    dlqs(a, 0, a.len() as isize - 1, 32, cmp);
}

fn dlqs<T: Copy>(a: &mut [T], mut left: isize, mut right: isize, mut depth: i32, cmp: &dyn Fn(&T, &T) -> i32) {
    loop {
        if depth == 0 {
            heapsort(a, left as usize, right as usize, cmp);
            return;
        }
        let mut i = left;
        let mut j = right;
        let mid = i + ((j - i) >> 1);
        swap_if_greater(a, cmp, i as usize, mid as usize);
        swap_if_greater(a, cmp, i as usize, j as usize);
        swap_if_greater(a, cmp, mid as usize, j as usize);
        let x = a[mid as usize];
        loop {
            while cmp(&a[i as usize], &x) < 0 {
                i += 1;
            }
            while cmp(&x, &a[j as usize]) < 0 {
                j -= 1;
            }
            if i > j {
                break;
            }
            if i < j {
                a.swap(i as usize, j as usize);
            }
            i += 1;
            j -= 1;
            if i > j {
                break;
            }
        }
        depth -= 1;
        if j - left <= right - i {
            if left < j {
                dlqs(a, left, j, depth, cmp);
            }
            left = i;
        } else {
            if i < right {
                dlqs(a, i, right, depth, cmp);
            }
            right = j;
        }
        if left >= right {
            break;
        }
    }
}

fn swap_if_greater<T: Copy>(a: &mut [T], cmp: &dyn Fn(&T, &T) -> i32, i: usize, j: usize) {
    if i != j && cmp(&a[i], &a[j]) > 0 {
        a.swap(i, j);
    }
}

fn intro<T: Copy>(a: &mut [T], lo: isize, mut hi: isize, mut depth: i32, cmp: &dyn Fn(&T, &T) -> i32) {
    while hi > lo {
        let size = hi - lo + 1;
        if size <= 16 {
            let (l, h) = (lo as usize, hi as usize);
            if size == 1 {
                return;
            }
            if size == 2 {
                swap_if_greater(a, cmp, l, h);
                return;
            }
            if size == 3 {
                swap_if_greater(a, cmp, l, h - 1);
                swap_if_greater(a, cmp, l, h);
                swap_if_greater(a, cmp, h - 1, h);
                return;
            }
            insertion(a, l, h, cmp);
            return;
        }
        if depth == 0 {
            heapsort(a, lo as usize, hi as usize, cmp);
            return;
        }
        depth -= 1;
        let p = partition(a, lo as usize, hi as usize, cmp) as isize;
        intro(a, p + 1, hi, depth, cmp);
        hi = p - 1;
    }
}

fn insertion<T: Copy>(a: &mut [T], lo: usize, hi: usize, cmp: &dyn Fn(&T, &T) -> i32) {
    for i in lo..hi {
        let mut j = i as isize;
        let t = a[i + 1];
        while j >= lo as isize && cmp(&t, &a[j as usize]) < 0 {
            a[(j + 1) as usize] = a[j as usize];
            j -= 1;
        }
        a[(j + 1) as usize] = t;
    }
}

fn partition<T: Copy>(a: &mut [T], lo: usize, hi: usize, cmp: &dyn Fn(&T, &T) -> i32) -> usize {
    let mid = lo + ((hi - lo) >> 1);
    swap_if_greater(a, cmp, lo, mid);
    swap_if_greater(a, cmp, lo, hi);
    swap_if_greater(a, cmp, mid, hi);
    let pivot = a[mid];
    a.swap(mid, hi - 1);
    let (mut left, mut right) = (lo, hi - 1);
    while left < right {
        left += 1;
        while cmp(&a[left], &pivot) < 0 {
            left += 1;
        }
        right -= 1;
        while cmp(&pivot, &a[right]) < 0 {
            right -= 1;
        }
        if left >= right {
            break;
        }
        a.swap(left, right);
    }
    a.swap(left, hi - 1);
    left
}

fn heapsort<T: Copy>(a: &mut [T], lo: usize, hi: usize, cmp: &dyn Fn(&T, &T) -> i32) {
    let n = hi - lo + 1;
    let mut i = n / 2;
    while i >= 1 {
        down_heap(a, i, n, lo, cmp);
        i -= 1;
    }
    let mut i = n;
    while i > 1 {
        a.swap(lo, lo + i - 1);
        down_heap(a, 1, i - 1, lo, cmp);
        i -= 1;
    }
}

fn down_heap<T: Copy>(a: &mut [T], mut i: usize, n: usize, lo: usize, cmp: &dyn Fn(&T, &T) -> i32) {
    let d = a[lo + i - 1];
    while i <= n / 2 {
        let mut child = 2 * i;
        if child < n && cmp(&a[lo + child - 1], &a[lo + child]) < 0 {
            child += 1;
        }
        if !(cmp(&d, &a[lo + child - 1]) < 0) {
            break;
        }
        a[lo + i - 1] = a[lo + child - 1];
        i = child;
    }
    a[lo + i - 1] = d;
}

/// `float.CompareTo` on the queue times (假设： comparer body).
fn cmp_time(a: &K2Item, b: &K2Item) -> i32 {
    if a.t < b.t {
        -1
    } else if a.t > b.t {
        1
    } else {
        0
    }
}

/// `Enemy._delayToBorn` / `_onlyDelayToBornOnTileStart` of a prefab
/// (`data/enemy_delay_to_born.json`, tools/extract_delay_to_born.py).
pub fn delay_to_born(prefab: &str) -> (f32, bool) {
    use std::sync::OnceLock;
    static D: OnceLock<std::collections::HashMap<String, (f32, bool)>> = OnceLock::new();
    let m = D.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(crate::rule_data_str!("enemy_delay_to_born.json")).expect("data/enemy_delay_to_born.json");
        v["nonzero"]
            .as_object()
            .map(|o| o.iter().map(|(k, r)| (k.clone(), (r[0].as_f64().unwrap_or(0.0) as f32, r[1].as_i64().unwrap_or(0) != 0))).collect())
            .unwrap_or_default()
    });
    m.get(prefab).copied().unwrap_or((0.0, false))
}

impl<S: Sink> Battle<S> {
    fn k2_dt(&self) -> f32 {
        self.dt.to_f64() as f32
    }

    /// K3 (`32`): `Enemy.get_delayToBorn` (read from
    /// the instructions): `_delayToBorn`, except that with
    /// `_onlyDelayToBornOnTileStart` set it is 0 on a `tile_start` /
    /// `tile_flystart` tile (and `_delayToBorn` elsewhere or off the map).
    /// 假设： the tile is the route's start cell (the enemy item's
    /// gridPosition when `_DealAction` reads it is not read).
    pub(crate) fn born_delay_of(&self, a: &crate::data::Action) -> f32 {
        let Some(t) = a.enemy else { return 0.0 };
        let (d, only_tile) = delay_to_born(&self.level.enemies[t].prefab);
        if d == 0.0 || !only_tile {
            return d;
        }
        let start = self.level.routes.get(a.route).and_then(|r| r.as_ref()).map(|r| r.start);
        match start.and_then(|c| self.level.tile(c)) {
            Some(tile) if tile.key == "tile_start" || tile.key == "tile_flystart" => 0.0,
            _ => d,
        }
    }

    /// K3: `BornState.OnTick`: `remaining -= dt`, at <= 0 the
    /// enemy switches to DEFAULT in that tick (假设： it acts from the
    /// next one). 假设： targetable and blockable while born (no BORN
    /// abnormal flags read). Returns whether the enemy was born this tick.
    pub(crate) fn enemy_born_tick(&mut self, uid: Uid) -> bool {
        let Some(i) = self.enemy_born.iter().position(|&(u, _)| u == uid) else { return false };
        let left = self.enemy_born[i].1 - self.dt;
        if left <= Fp::ZERO {
            self.enemy_born.swap_remove(i);
            // PC BornState.OnExit ad6190: native-default delay-update config
            // (InternalConfig ctor3e57360 +0x15=true) and alive force Locate.
            // This is the source producer, not an extra birth frame/timer.
            if self.delay_update_tile_for_enemy&&self.world.alive[uid as usize] {self.update_enemy_current_tile(uid,true);}
        } else {
            self.enemy_born[i].1 = left;
        }
        true
    }

    /// One scheduler tick of the native coroutine chain.
    pub(crate) fn phase_scheduler_k2(&mut self) {
        if self.sched.done {
            return;
        }
        let dt = self.k2_dt();
        let mut k2 = match self.sched.k2.take() {
            Some(k) => k,
            // `SchedulerDriver.OnGameStart` -> DoScheduleMain ->
            // `CoroutineSimulator.StartCoroutine`, which runs the
            // first MoveNext at once: `_DealWave(0)` state 0 and its
            // predelay wait start before battle frame 1 (假设： frame 0).
            None if !self.level.waves.is_empty() => {
                let mut k = K2Sched::new();
                k.state = K2State::PreWait { wave: 0, until: wait_frames(self.level.waves[0].pre_delay.to_f64() as f32, dt) };
                k
            }
            None => K2Sched::new(),
        };
        let now = self.frame;
        loop {
            let st = std::mem::replace(&mut k2.state, K2State::Done);
            match st {
                K2State::Done => {
                    self.sched.done = true;
                    break;
                }
                K2State::WaveStart(w) => {
                    if w >= self.level.waves.len() {
                        k2.state = K2State::Done;
                        continue;
                    }
                    if let Err(why)=self.act46_battle_event(44){self.refuse(crate::backend::Mech::LevelRunes,why);}
                    k2.wave_start = self.play_time;
                    let n = wait_frames(self.level.waves[w].pre_delay.to_f64() as f32, dt);
                    k2.state = K2State::PreWait { wave: w, until: now + n };
                }
                K2State::PreWait { wave, until } => {
                    if now < until {
                        k2.state = K2State::PreWait { wave, until };
                        break;
                    }
                    self.k2_begin_fragment(&mut k2, wave, 0, now, dt);
                }
                K2State::Queue { wave, frag, items, mut i, mut last, mut wait_until, hold_until } => {
                    if now < hold_until {
                        k2.state = K2State::Queue { wave, frag, items, i, last, wait_until, hold_until };
                        break;
                    }
                    if i >= items.len() {
                        // ExecuteActionQueue ends; `WaitWhileFixed` yields.
                        k2.state = K2State::BlockWait { wave, frag, eval_from: now + 1 };
                        break;
                    }
                    let it = items[i];
                    match wait_until {
                        None if last < it.t => {
                            let n = wait_frames(it.t - last, dt);
                            k2.state = K2State::Queue { wave, frag, items, i, last, wait_until: Some(now + n), hold_until };
                            break;
                        }
                        Some(u) if now < u => {
                            k2.state = K2State::Queue { wave, frag, items, i, last, wait_until, hold_until };
                            break;
                        }
                        _ => {}
                    }
                    wait_until = None;
                    last = it.t;
                    i += 1;
                    if !it.valid {
                        // `isValid` false: no executor, no frame.
                        k2.state = K2State::Queue { wave, frag, items, i, last, wait_until, hold_until: now };
                        continue;
                    }
                    self.k2_execute(&mut k2, wave, frag, it);
                    // The executor yields the frame token once.
                    k2.state = K2State::Queue { wave, frag, items, i, last, wait_until, hold_until: now + 1 };
                    break;
                }
                K2State::BlockWait { wave, frag, eval_from } => {
                    if now < eval_from {
                        k2.state = K2State::BlockWait { wave, frag, eval_from };
                        break;
                    }
                    if k2.block_counter > 0 {
                        k2.state = K2State::BlockWait { wave, frag, eval_from: now + 1 };
                        break;
                    }
                    self.k2_begin_fragment(&mut k2, wave, frag + 1, now, dt);
                }
                K2State::WaveWait { wave, eval_from, cap_until } => {
                    if now < eval_from {
                        k2.state = K2State::WaveWait { wave, eval_from, cap_until };
                        break;
                    }
                    // _CheckWaveNotFinish through the game mode's
                    // TryHookCheckWaveNotFinish (roguelike duel / deify).
                    let not_finish = self.game_mode_wave_not_finish(self.sched.wave_live > 0);
                    if not_finish && !cap_until.is_some_and(|c| now >= c) {
                        k2.state = K2State::WaveWait { wave, eval_from: now + 1, cap_until };
                        break;
                    }
                    // `m_managedWaveEnemies.Clear`: whoever is still alive
                    // no longer holds a wave; queued summons are counted when
                    // they come (M1 counts them from the queue already).
                    if not_finish {
                        self.finish_current_wave();
                    }
                    let n = wait_frames(self.level.waves[wave].post_delay.to_f64() as f32, dt);
                    k2.state = K2State::PostWait { wave, until: now + n };
                    break;
                }
                K2State::PostWait { wave, until } => {
                    if now < until {
                        k2.state = K2State::PostWait { wave, until };
                        break;
                    }
                    k2.state = if wave + 1 < self.level.waves.len() { K2State::WaveStart(wave + 1) } else { K2State::Done };
                }
            }
        }
        self.sched.k2 = Some(k2);
    }

    /// `_DealWave` yields `_DealFragment(frag)`, or its wave-end wait after the
    /// last fragment.
    fn k2_begin_fragment(&mut self, k2: &mut K2Sched, wave: usize, frag: usize, now: u32, dt: f32) {
        let w = &self.level.waves[wave];
        if frag >= w.fragments.len() {
            let cap = if wave + 1 < self.level.waves.len() && w.max_wait >= Fp::ZERO {
                Some(now + wait_frames(w.max_wait.to_f64() as f32, dt))
            } else {
                None
            };
            k2.state = K2State::WaveWait { wave, eval_from: now + 1, cap_until: cap };
            return;
        }
        let f = &w.fragments[frag];
        k2.frag_start = self.play_time + f.pre_delay;
        k2.block_counter = 0;
        let fpre = f.pre_delay.to_f64() as f32;
        let mut items: Vec<K2Item> = Vec::new();
        let mut refusals: Vec<String> = Vec::new();
        for (ai, a) in f.actions.iter().enumerate() {
            // K3: an action the preprocessor removed is not in the array.
            if self.sched.k3_queue && !self.sched.valid[wave][frag][ai] {
                continue;
            }
            // `ActionData.isValid` (假设： set by the scheduler
            // preprocessors, device-backed, see the K2 report): false for a
            // hidden-group action whose group is off, for a random-group
            // member not drawn, and for the drawn "nothing" member (empty
            // key). Such actions are still queued (`_DealFragment` only
            // filters `CheckActionEnabled`, here every action) and keep their
            // waits.
            let valid = self.sched.valid[wave][frag][ai] && !(!self.sched.unprocessed && a.group.is_some() && a.key.is_empty());
            let mut time = a.pre_delay.to_f64() as f32 + fpre;
            match a.ty {
                0 => {
                    {
                        let d = self.born_delay_of(a);
                        if d != 0.0 {
                            time -= d;
                            if time <= 0.0 {
                                time = 0.0;
                            }
                        }
                    }
                    let interval = a.interval.to_f64() as f32;
                    for k in 0..a.count.max(0) {
                        items.push(K2Item { t: time + interval * k as f32, action: ai, k, kind: K2Kind::Action, valid });
                    }
                    // The companions are new `ActionData` (ctor:
                    // isValid = 1), made for every queued SPAWN.
                    if a.auto_preview {
                        let base = (time - 3.0) + 0.0;
                        for k in 0..2 {
                            items.push(K2Item { t: base + 0.3_f32 * k as f32, action: ai, k, kind: K2Kind::Preview, valid: true });
                        }
                    }
                    if a.auto_display {
                        items.push(K2Item { t: time, action: ai, k: 0, kind: K2Kind::DisplayInfo, valid: true });
                    }
                    if a.block_fragment {
                        k2.block_counter += a.count;
                    }
                }
                1 => {
                    for k in 0..2 {
                        items.push(K2Item { t: time + 0.3_f32 * k as f32, action: ai, k, kind: K2Kind::Action, valid });
                    }
                    if a.block_fragment {
                        k2.block_counter += 2;
                    }
                }
                _ => {
                    items.push(K2Item { t: time, action: ai, k: 0, kind: K2Kind::Action, valid });
                    if a.block_fragment {
                        k2.block_counter += 1;
                    }
                }
            }
        }
        for d in refusals {
            self.refuse(Mech::EnemyBornDelay, d);
        }
        {
            legacy_qsort(&mut items, &cmp_time);
        }
        if items.is_empty() {
            k2.state = K2State::BlockWait { wave, frag, eval_from: now + 1 };
        } else {
            k2.state = K2State::Queue { wave, frag, items, i: 0, last: 0.0, wait_until: None, hold_until: now };
        }
    }

    /// The item's executor (state 0 of `_DoSpawn` / `_DoPreviewCursor` /
    /// `_DoDisplayEnemyInfo` /...), then `_OnActionExecuted`.
    fn k2_execute(&mut self, k2: &mut K2Sched, wave: usize, frag: usize, it: K2Item) {
        // Clone the action descriptor before executing it: spawning mutates
        // the battle and may lazily compile its route.
        let a = self.level.waves[wave].fragments[frag].actions[it.action].clone();
        let block = a.block_fragment;
        match it.kind {
            // Route preview cursor / enemy info panel: presentation only.
            K2Kind::Preview => {}
            K2Kind::DisplayInfo => {
                {
                    let key = a.key.clone();
                    self.display_enemy_info(&key);
                }
            }
            K2Kind::Action => {
                if a.ty == 1 {
                    // PREVIEW_CURSOR: presentation only.
                } else if a.ty == 0 && a.key.is_empty() {
                    // A chosen "nothing" member: `_DoSpawn` creates no enemy
                    // and still yields.
                } else {
                    let e = Entry { wave_start: Some(k2.wave_start), time: Fp::ZERO, frag_start: k2.frag_start, wave, frag, action: it.action, k: it.k };
                    let n0 = self.world.len();
                    let spawn = a.ty == 0;
                    self.execute_action(e);
                    if spawn && self.world.len() > n0 {
                        self.apply_action_spawn_options(n0 as Uid, &a);
                    }
                    // K3: every new enemy enters BornState (Enemy.States.BornState.OnEnter
                    // ad6030: remaining = delayToBorn, or 0). With 0 the first OnTick
                    // (ad6310: remaining -= dt <= 0) only switches state, so the enemy
                    // first moves two frames after birth (PC rule-spec 02-01 every-frame
                    // evidence: born f, still f+1, first step f+2).
                    if spawn && self.world.len() > n0 {
                        let d = self.born_delay_of(&a);
                        self.enemy_born.push(((self.world.len() - 1) as Uid, Fp::from_f32(d)));
                    }
                }
                if block {
                    k2.block_counter -= 1;
                }
            }
        }
    }

    /// `Scheduler.FinishCurrentWave(false)` (rule-spec read): the
    /// non-plugin path clears `m_managedWaveEnemies` (+0xc0; List.Clear:
    /// size 0, version + 1); the final-enemies list (+0xc8) is cleared only
    /// for `alsoFinishFinalEnemies`. As the K2 wave-end clear: whoever is
    /// alive no longer holds the wave; enemies spawned later (the rest of the
    /// current wave's queue, queued summons) are counted when they come.
    pub(crate) fn finish_current_wave(&mut self) {
        // [STUB Scheduler.FinishCurrentWave] Fake-dead enemies still belong
        // to the managed wave. A mode's finish-wave buff may run before its
        // reborn owner re-enters live_enemies; retain that UID as unmanaged.
        let mut live: Vec<Uid> = self.live_enemies.clone();
        live.extend_from_slice(&self.reborning_units);
        for u in live {
            if !self.sched.unmanaged.contains(&u) {
                self.sched.unmanaged.push(u);
            }
        }
        self.sched.wave_live = self.pending_summons.iter().filter(|p| p.counted).count() as u32;
    }

    /// An enemy counted in `wave_live` died, escaped or fell (`m_managed
    /// WaveEnemies.Remove`); one the K2 wave-end clear already let go of is
    /// not counted again.
    pub(crate) fn wave_enemy_gone(&mut self, uid: Uid) {
        if self.world.enemy_marked_killed[uid as usize] { return; }
        if !self.sched.unmanaged.is_empty() {
            if let Some(p) = self.sched.unmanaged.iter().position(|&x| x == uid) {
                self.sched.unmanaged.swap_remove(p);
                return;
            }
        }
        self.sched.wave_live -= 1;
    }

    /// [STUB Scheduler.m_managedWaveEnemies] Adding/removing the same UID is
    /// idempotent. Runtime-route birth is initially unmanaged; its containing
    /// summon ability can then apply the authored managedByScheduler flag.
    pub(crate) fn set_wave_enemy_managed(&mut self, uid: Uid, managed: bool) {
        let u = uid as usize;
        if self.world.enemy_marked_killed[u]
            || (!self.world.alive[u] && !self.reborning_units.contains(&uid)) { return; }
        let present = self.sched.unmanaged.contains(&uid);
        if managed && present {
            self.sched.unmanaged.retain(|&u| u != uid);
            self.sched.wave_live += 1;
        } else if !managed && !present {
            self.sched.wave_live -= 1;
            self.sched.unmanaged.push(uid);
        }
    }

    /// Scheduler d__129 989760 and d__130 98a4c0 register the final and
    /// current-wave collections independently. dontBlockWave only affects
    /// the latter; unmanaged summons can remain alive after battle clears.
    pub(crate) fn set_summoned_enemy_managed(&mut self, uid: Uid, managed: bool, dont_block_wave: bool) {
        self.set_wave_enemy_managed(uid, managed && !dont_block_wave);
        self.branch_runtime.set_finish_blocker(uid, managed);
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../../ak_game/tests/support/text_enemy_wave_membership.rs"]
mod wave_membership_tests;
