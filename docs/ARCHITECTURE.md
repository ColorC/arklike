# Architecture: Single Core Loop + Pluggable Rule Packs

This workspace implements **one deterministic battle simulation loop** inside `td_core` (`arklike-core`), shared by both standalone JSON content packs (`packs/starter`) and full external-data rule mods (`ak_rules`).

## Layer Diagram

```text
+-----------------------------------------------------------------------+
| Interfaces                                                            |
|   CLI runner / verifier             |   WebAssembly (4-fn C ABI)      |
|   + zero-asset browser demo (web/)  |   pictogram figures + GLSL VFX  |
+-------------------------------------+---------------------------------+
| Rule Policies & Content (8 slot implementations + phase hooks + data) |
|   SimpleRules + packs/starter       |   Rule mod (e.g. ak_rules)      |
+-------------------------------------+---------------------------------+
| td_core — THE ONLY BATTLE LOOP & SIMULATION CORE                      |
|   engine (Phase, BattleDriver, step_tick, run_ticks, run_to_end)      |
|   slots  (PhasePolicy, AttackTimingPolicy, BlockPolicy,               |
|           SpChargePolicy, TargetingPolicy, SteeringPolicy,            |
|           FacingPolicy, RouteSmoothingPolicy, RulesBox, SimpleRules)  |
|   event  (Event, Payload, Sink, NullSink, JsonlSink + SHA-256)        |
|   session (Operation, Replay, SnapshotMeta)                           |
|   world | buff | attributes | fp | rng | route | path_field           |
|   steering | facing | block_balancer | selector | grid_range | pack   |
+-----------------------------------------------------------------------+
```

## Single Unified Loop (`td_core::engine`)

Every battle—whether driven by `td_core::pack` or a full rule mod—executes through
`td_core::engine::step_tick` and `td_core::engine::run_to_end` via the `BattleDriver` trait:

1. `FrameAdvance` — increments frame counter and advances `play_time` by `PhasePolicy::fixed_delta()`.
2. `Cost` — deployment cost regeneration.
3. `Deck` — squad / card redeploy cooldowns.
4. `Units` — buffs, HP/SP recovery, movement, blocking, target selection, attacks, projectiles.
5. `Map` — tile auras and terrain effects.
6. `PlayerInput` — queued commands (`Deploy`, `Retreat`, `Skill`, scripted orders).
7. `Scheduler` — wave spawning and registered rule-mod per-tick hooks.
8. `LateUpdate` — coroutines, cleanup, and win/loss/timeout settlement.

## Eight Pluggable Mechanism Slots (`td_core::slots`)

Every domain-specific mechanic has a self-contained, straightforward default in
`td_core` (`SimpleRules`) and can be replaced statically (via `RulePolicies`) or
at runtime (via `RulesBox` and `Battle::with_rules`):

1. **`PhasePolicy`** — tick rate, fixed delta, 8-phase execution order, and pre/post-FSM buff boundary.
2. **`AttackTimingPolicy`** — base attack interval + attack-speed scaling and strike wind-up timing.
3. **`BlockPolicy`** — search period, intercept radius, block eligibility, and blocked-unit offset spacing (`block_balancer`).
4. **`SpChargePolicy`** — per-second (`SpRecoveryTimer` or linear), on-attack, and on-hit SP recovery.
5. **`TargetingPolicy`** — attack and heal candidate sorting and tie-breaking (`selector`).
6. **`SteeringPolicy`** — seek/avoidance velocity integration and obstacle boundary sliding/reflection (`steering`).
7. **`FacingPolicy`** — turning distance threshold and 4-way direction quantization (`facing`).
8. **`RouteSmoothingPolicy`** — collinearity tolerance and line-of-sight waypoint simplification (`route`, `path_field`).

`td_core::pack::battle::Battle` wires 7 of the 8 slots directly (`SteeringPolicy` is reserved for continuous 2D flow-field movers, whereas `pack` advances enemies along 1D route arc length to support teleport edges and 1D displacement cleanly). See [SLOTS_AND_EXTENDING.md](SLOTS_AND_EXTENDING.md) for examples.

## Determinism & Zero-Asset Presentation

- **Q32.32 fixed-point (`td_core::fp::Fp`)** + **55-state subtractive RNG (`td_core::rng::SubtractiveRng`)** + **`#![forbid(unsafe_code)]`** in `td_core`, with zero filesystem I/O, zero system clock or environment reads, zero bit-cast float constants, and zero magic hex tables.
- **Browser demo (`web/`)** renders all units and hostiles as procedural restroom/elevator-sign pictograms with a WebGL/GLSL fragment shader VFX overlay — zero bitmap, audio, or 3D model assets. See [ART_INTEGRATION.md](ART_INTEGRATION.md) for attaching your own sprites, skeletal rigs, and effects.
