# Swapping Mechanism Slots & Extending `td_core`

`td_core` separates the fixed 8-phase simulation loop (`td_core::engine`) from
game-specific mechanics at three layers:

1. **Data-driven content packs** — define tiles, units, enemies, skills, buffs,
   effects, selectors, and levels in JSON ([CONTENT_FORMAT.md](CONTENT_FORMAT.md)).
2. **Eight pluggable mechanism slots (`td_core::slots::RulePolicies`)** — swap
   timing, attack intervals, blocking, SP recovery, targeting, steering, facing,
   or route smoothing without forking the loop.
3. **Code extension hooks (`Registry` and `BattleDriver`)** — attach custom
   effects/behaviors to content packs, or implement a complete rule mod on top
   of `td_core::engine`.

---

## 1. The Eight Mechanism Slots (`td_core::slots`)

All eight policies are aggregated by `RulePolicies` and have simple defaults in
`SimpleRules`:

| Slot | Trait | What it controls | Default (`SimpleRules`) |
|---|---|---|---|
| 1 | `PhasePolicy` | Tick rate (`ticks_per_second`), fixed step (`fixed_delta`), phase order (`phases`), pre/post-FSM buff boundary (`post_fsm_buff_order`) | 30 TPS, exact `1/30`, buff-first order |
| 2 | `AttackTimingPolicy` | Total attack cycle (`interval`) and pre-hit delay (`windup`) from base interval & attack speed | `max(dt, base * 100 / clamp(aspd, 10, 600))`, `windup = 0` |
| 3 | `BlockPolicy` | Search cadence (`search_period_ticks`), intercept radius (`intercept_radius_sq`), eligibility (`can_block`), blocked unit spacing (`blocked_offset`) | Every tick, radius `0.5`, radial-fan spacing |
| 4 | `SpChargePolicy` | `sp_delta` for `PerSecond` / `OnAttack` / `OnHit` / `Manual` and periodic `SpRecoveryTimer` stepping | Linear `base_rate * mul * dt` / `base_rate * mul` |
| 5 | `TargetingPolicy` | `compare_attack` and `compare_heal` ordering over `TargetCandidate` | Taunt → blocked-by-self → optional air → nearest goal → uid; lowest HP ratio for heals |
| 6 | `SteeringPolicy` | 2D seek, neighbor separation, and obstacle wall sliding (`step_steering`) | Simple seek + repulsion + axis wall slide (used by 2D flow-field mods) |
| 7 | `FacingPolicy` | Turning distance threshold (`should_turn`) and 4-way quantization (`quantize_direction`) | `0.2`-tile threshold, `0.01` deadzone |
| 8 | `RouteSmoothingPolicy` | Collinearity tolerance and line-of-sight waypoint shortcutting (`smooth_waypoints`) | LOS shortcutting + `0.01` collinearity filter |

---

## 2. Swapping Slots in `td_core::pack::battle::Battle`

`Battle` holds a `RulesBox` (`Arc<dyn DynRulePolicies>`), so any struct
implementing `RulePolicies + Send + Sync + 'static` can replace one or more
slots at runtime via `Battle::with_rules`:

```rust
use std::sync::Arc;
use td_core::fp::Fp;
use td_core::pack::prelude::*;
use td_core::slots::{
    AttackTiming, AttackTimingPolicy, RulePolicies, RulesBox, SimpleAttackTiming,
    SimpleBlockPolicy, SimpleFacingPolicy, SimplePhasePolicy, SimpleRouteSmoother,
    SimpleRules, SimpleSpPolicy, SimpleSteeringPolicy, SimpleTargetingPolicy,
    SpChargePolicy, SpTrigger,
};

#[derive(Default)]
struct FastSpSlowAttackTiming;

impl AttackTimingPolicy for FastSpSlowAttackTiming {
    fn compute_timing(&self, base_interval: Fp, attack_speed: Fp, dt: Fp) -> AttackTiming {
        let base = SimpleAttackTiming.compute_timing(base_interval, attack_speed, dt);
        AttackTiming {
            interval: base.interval.mul(Fp::from_ratio(3, 2)), // 1.5x slower interval
            windup: dt.mul(Fp::from_int(3)),                   // 3-tick wind-up
        }
    }
}

#[derive(Default)]
struct TurboSpPolicy;

impl SpChargePolicy for TurboSpPolicy {
    fn sp_delta(&self, trigger: SpTrigger, base_rate: Fp, rate_multiplier: Fp, dt: Fp) -> Fp {
        SimpleSpPolicy
            .sp_delta(trigger, base_rate, rate_multiplier, dt)
            .mul(Fp::from_int(2)) // 2x SP recovery
    }
}

#[derive(Default)]
struct CustomRules {
    base: SimpleRules,
    attack: FastSpSlowAttackTiming,
    sp: TurboSpPolicy,
}

impl RulePolicies for CustomRules {
    type Phases = SimplePhasePolicy;
    type Attack = FastSpSlowAttackTiming;
    type Block = SimpleBlockPolicy;
    type Sp = TurboSpPolicy;
    type Targeting = SimpleTargetingPolicy;
    type Steering = SimpleSteeringPolicy;
    type Facing = SimpleFacingPolicy;
    type RouteSmoothing = SimpleRouteSmoother;

    fn phases(&self) -> &Self::Phases { &self.base.phases }
    fn attack(&self) -> &Self::Attack { &self.attack }
    fn block(&self) -> &Self::Block { &self.base.block }
    fn sp(&self) -> &Self::Sp { &self.sp }
    fn targeting(&self) -> &Self::Targeting { &self.base.targeting }
    fn steering(&self) -> &Self::Steering { &self.base.steering }
    fn facing(&self) -> &Self::Facing { &self.base.facing }
    fn route_smoothing(&self) -> &Self::RouteSmoothing { &self.base.route_smoothing }
}

fn start_with_custom_rules(pack: Arc<ContentPack>, cfg: BattleConfig) -> Result<Battle, BattleError> {
    Battle::with_rules(pack, cfg, Registry::new(), RulesBox::new(CustomRules::default()))
}
```

Use `Battle::restore_with_rules` and `td_core::pack::replay::run_with_rules` to
restore snapshots or replay command logs under the same custom rule bundle.

---

## 3. Custom Effects and Behaviors (`Registry`)

When a content pack needs a mechanic beyond the built-in effect vocabulary, it
references named handlers registered in `td_core::pack::battle::Registry`.

### Custom Effects

Content JSON:

```json
{
  "id": "tithe",
  "sp": { "cost": 12 },
  "trigger": "manual",
  "effects": [
    {
      "do": "custom",
      "name": "tithe",
      "params": { "rate": 0.25 },
      "to": { "scope": "area_self", "side": "enemies", "radius": 3 }
    }
  ]
}
```

Host registration:

```rust
use td_core::pack::prelude::*;

let registry = Registry::new().effect("tithe", |battle, call| {
    let rate = call.params["rate"].as_f64().unwrap_or(0.0);
    for &target in call.targets {
        let lost = battle.damage(call.owner, target, Fp::from_int(30), DamageKind::True);
        battle.add_cost(lost.mul(Fp::from_data(rate)));
    }
});
let battle = Battle::with_registry(pack, config, registry)?;
```

### Custom Per-Tick Behaviors

Content JSON:

```json
{ "id": "totem", "deploy": "summon", "stats": { "hp": 400 }, "behavior": "pulse" }
```

Host registration:

```rust
let registry = Registry::new().behavior("pulse", |battle, id| {
    if battle.tick() % 90 == 0 {
        battle.heal(id, id, Fp::from_int(10));
    }
});
```

### Handler Rules

1. **Stay deterministic.** Use only battle state, `Fp` fixed-point math, and
   `battle.rng()`. Avoid system clocks, thread-locals, `HashMap` iteration order,
   or non-deterministic floating point.
2. **Keep state inside the battle.** Handlers are not serialized into snapshots;
   re-supply the same `Registry` and `RulesBox` when calling `Battle::restore_with_rules`.
3. **Fail fast on missing handlers.** `ContentPack::custom_effect_names()` and
   `custom_behavior_names()` report all required names; `Battle::with_registry`
   returns `BattleError::MissingHandler` if any handler is unregistered.

---

## 4. Building a Full Rule Mod (`td_core::engine::BattleDriver`)

If a game mod brings its own data schema, world columns, or phase-specific
subsystems (for example, terrain hazards, relic triggers, or custom unit state
machines), implement `td_core::engine::BattleDriver` instead of writing a second
loop:

```rust
use td_core::engine::{step_tick, run_to_end, BattleDriver};
use td_core::slots::RulePolicies;

impl BattleDriver for MyModBattle {
    type Policies = MyModRules;
    type Outcome = MyOutcome;

    fn policies(&self) -> &Self::Policies { &self.rules }
    fn frame(&self) -> u32 { self.frame }
    fn outcome(&self) -> Option<Self::Outcome> { self.outcome }

    fn on_frame_advance(&mut self) { /* frame++, play_time += fixed_delta() */ }
    fn on_cost(&mut self) { /* cost regeneration */ }
    fn on_deck(&mut self) { /* redeploy cooldowns */ }
    fn on_units(&mut self) { /* movement, blocking, targeting, combat, buffs */ }
    fn on_map(&mut self) { /* tile effects */ }
    fn on_player_input(&mut self) { /* queued player/script commands */ }
    fn on_scheduler(&mut self) { /* wave spawns & mod hooks */ }
    fn on_late_update(&mut self) { /* cleanup & win/loss checks */ }
}
```

Advancing the battle then delegates straight to `td_core::engine::step_tick(self)`
and `td_core::engine::run_to_end(self, max_ticks)`.
