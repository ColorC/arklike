# Content Pack Format (Format Version 1)

A standalone `td_core::pack` content pack is a directory (or an in-memory map
from relative path to UTF-8 JSON text) of data documents. The loader rejects
unknown fields so typos fail loudly, and validates every cross-reference before
any battle starts.

```text
my-pack/
  pack.json          manifest (required)
  tiles.json         [ tile, ... ]
  enemies.json       [ enemy, ... ]
  units.json         [ unit, ... ]
  skills.json        [ skill, ... ]
  buffs.json         [ buff, ... ]
  levels/<id>.json   one level per file
  replays/<id>.json  optional recorded replays (ignored by pack loader)
  plans/<id>.json    optional build-order plans (ignored by pack loader)
```

Each category may alternatively be split into a directory of JSON files (e.g.
`units/knight.json`), each containing one object or an array. Files are loaded
in sorted path order.

Conventions:

- **Seconds** are decimal numbers; the default `PhasePolicy` runs at 30 ticks
  per second (`TICKS_PER_SECOND = 30`).
- **Tiles** are measured in grid units; a unit placed on tile `(x, y)` sits at
  `(x, y)`, so tile centers are integers and distances are Euclidean.
- *default* shows the value used when a field is omitted; fields without a
  default are required.

## Safety Limits

To safely load untrusted packs, the loader refuses unit range extents above 32
tiles, spawn action counts above 10,000, `summon`/`spawn` counts above 64,
numbers outside roughly `±1e9`, and unknown fields. Fixed-point division by zero
in `td_core::fp::Fp` returns `0` instead of panicking.

## `pack.json`

| Field | Type | Default | Meaning |
|---|---|---|---|
| `id` | string | required | Pack identifier referenced by snapshots and replays |
| `name` | string | `""` | Display name |
| `version` | string | `""` | Free-text version string |
| `format` | integer | required | Must be `1` |
| `description` | string | `""` | Free-text summary |

## Tiles

```json
{
  "id": "mud",
  "name": "Mud",
  "glyph": ",",
  "walkable": true,
  "deploy": "ground",
  "aura": { "buff": "bogged", "affects": "enemies", "linger": 0.5 }
}
```

| Field | Type | Default | Meaning |
|---|---|---|---|
| `id` | string | required | Referenced by `map.legend` in levels |
| `name` | string | `""` | Display name |
| `glyph` | 1-char string | none | Used by ASCII/terminal renderers |
| `walkable` | bool | `false` | Whether ground enemies may walk across this tile |
| `deploy` | `none` \| `ground` \| `high` \| `any` | `none` | Which unit deploy classes can stand here |
| `aura` | object | none | Applies a buff each tick to entities standing on the tile |

`aura` fields: `buff` (buff id), `affects` (`enemies`, `allies`, or `any`;
default `enemies`), `linger` (seconds the buff remains after leaving; default
`0.5`).

`ground` units deploy on `ground`/`any`; `high` units deploy on `high`/`any`;
`any` units deploy on every deployable tile. Flying enemies ignore `walkable`.

## Enemies

```json
{
  "id": "thornshot",
  "name": "Thornshot",
  "glyph": "t",
  "move": "ground",
  "speed": 0.55,
  "stats": { "hp": 700, "atk": 150, "def": 15, "res": 0 },
  "attack_interval": 1.8,
  "attack": { "kind": "physical", "radius": 2.4, "projectile_speed": 8, "stop_to_attack": true }
}
```

| Field | Type | Default | Meaning |
|---|---|---|---|
| `id`, `name`, `glyph` | string | | Identifier, display name, single-char glyph |
| `move` | `ground` \| `air` | `ground` | Ground enemies follow walkable paths and can be blocked; air enemies fly straight |
| `speed` | number | required | Tiles per second (must be positive) |
| `leak_cost` | integer | `1` | Lives lost when reaching the goal |
| `stats` | [Stats](#stats) | required | `hp` must be positive |
| `attack_interval` | seconds | `1` | Base interval between attacks |
| `attack` | [Attack](#attacks) | physical, melee | Attack parameters |
| `skills` | string[] | `[]` | Skill ids (enemies only activate `auto` skills) |
| `passives` | string[] | `[]` | Permanent buffs applied on spawn |
| `tags` | string[] | `[]` | Free-form tags for selector filters |
| `behavior` | string | none | Custom per-tick behavior handler ([SLOTS_AND_EXTENDING.md](SLOTS_AND_EXTENDING.md)) |

## Stats

`{ "hp", "atk", "def", "res" }`, all defaulting to `0`. `def` is flat physical
defense; `res` is percentage magical resistance (`0..=100`).

## Attacks

| Field | Type | Default | Meaning |
|---|---|---|---|
| `kind` | `physical` \| `magical` \| `true` \| `heal` | `physical` | `heal` targets injured allies instead of enemies (units only) |
| `count` | integer | `1` | Primary targets struck per attack |
| `splash` | tiles | `0` | Radius around each primary target that also receives the hit |
| `projectile_speed` | tiles/s | `0` | `0` = instant hit; positive = homing projectile |
| `hits_air`, `hits_ground` | bool | `true` | Legal target movement kinds |
| `on_hit` | effects | `[]` | Effects triggered per primary hit (`"to": "target"` addresses the struck entity) |
| `radius` | tiles | `0` | **Enemies only**: ranged attack radius (`0` = melee against blocker only) |
| `stop_to_attack` | bool | `false` | **Enemies only**: pause movement while a target is in range |

## Units

```json
{
  "id": "bowman",
  "name": "Hillbow",
  "glyph": "A",
  "class": "archer",
  "deploy": "high",
  "cost": 9,
  "redeploy": 15,
  "block": 0,
  "stats": { "hp": 800, "atk": 300, "def": 20, "res": 0 },
  "attack_interval": 1.0,
  "range": { "circle": 3.2 },
  "attack": { "kind": "physical", "projectile_speed": 9 },
  "skills": ["volley"]
}
```

| Field | Type | Default | Meaning |
|---|---|---|---|
| `id`, `name`, `glyph` | string | | Identifier, display name, single-char glyph |
| `class` | string | `""` | Free-form class label matched by `filter.class` |
| `deploy` | `ground` \| `high` \| `any` \| `summon` | required | Placement restriction; `summon` units are spawned via `summon` effects |
| `cost` | integer | `0` | Deployment cost |
| `redeploy` | seconds | `0` | Cooldown after retreat or defeat |
| `retreat_refund` | fraction | `0.5` | Fraction of `cost` refunded on retreat (floored) |
| `block` | integer | `1` | Ground enemies held simultaneously |
| `stats`, `attack_interval`, `attack`, `skills`, `passives`, `tags`, `behavior` | | | Same as enemies |
| `range` | [Range](#ranges) | `{"tiles": [[1, 0]]}` | Attackable tile offsets when facing `right` |
| `lifetime` | seconds | `0` | Summons only: duration before despawn (`0` = permanent) |

### Ranges

Offsets are authored for facing **right** (`+x`) and rotated automatically for
`down`, `left`, and `up` (`y` increases downward). The unit's own tile is always
included.

- `{ "circle": r }` — all tiles whose center lies within radius `r`.
- `{ "tiles": [[dx, dy], ...] }` — explicit relative tile offsets.
- `{ "rect": { "front": n, "back": m, "half_width": w } }` — rectangle `n`
  tiles forward, `m` behind (default `0`), and `w` to each side (default `0`).

### Blocking, Targeting, Timing, SP, Facing & Route Smoothing

All of these mechanics are executed through `Battle`'s active `RulePolicies`
slots (`SimpleRules` by default, replaceable via `Battle::with_rules`):

- **Blocking (`BlockPolicy`)**: ground enemies within `intercept_radius_sq()` of
  a living ground unit with free block capacity are intercepted on the policy's
  `search_period_ticks()` cadence and placed using `blocked_offset`.
- **Targeting (`TargetingPolicy`)**: attack and heal candidates are sorted via
  `compare_attack` and `compare_heal`.
- **Attack Timing (`AttackTimingPolicy`)**: cycle cooldowns are computed via
  `compute_timing(base_interval, attack_speed, dt)`.
- **SP Recovery (`SpChargePolicy`)**: `time` / `attack` / `hit` SP increments
  flow through `sp_delta`.
- **Facing (`FacingPolicy`)**: enemy facing directions update along route
  segments and ranged targets via `should_turn` and `quantize_direction`.
- **Route Smoothing (`RouteSmoothingPolicy`)**: ground routes between teleport
  edges are simplified via `smooth_waypoints`.

## Skills

| Field | Type | Default | Meaning |
|---|---|---|---|
| `id`, `name` | string | | Identifier and display name |
| `sp.gain` | `time` \| `attack` \| `hit` \| `none` | `time` | How SP accumulates |
| `sp.rate` | number | `1` | Base SP per second or per trigger (scaled by `sp_rate` stat) |
| `sp.cost` | number | required | SP required to activate (positive) |
| `sp.initial` | number | `0` | Initial SP when deployed/spawned |
| `trigger` | `manual` \| `auto` | `manual` | Manual (`skill` command) or automatic when ready |
| `duration` | seconds | `0` | `0` = instant; positive = active duration (SP paused while active) |
| `needs_target` | bool | `false` | Require an in-range attack target to activate |
| `when.hp_below` | fraction | none | Auto-skill condition: owner HP ratio below threshold |
| `effects` | effects | `[]` | Effects run on skill activation |
| `end_effects` | effects | `[]` | Effects run when a timed skill finishes |

## Buffs

| Field | Type | Default | Meaning |
|---|---|---|---|
| `id`, `name` | string | | Identifier and display name |
| `tags` | string[] | `[]` | Tags addressed by `remove_buff` |
| `duration` | seconds | `0` | Default duration (`0` = permanent) |
| `stacking` | `refresh` \| `stack` \| `independent` \| `ignore` | `refresh` | Re-application rule |
| `max_stacks` | integer | `1` | Stack cap for `stack` mode |
| `mods` | modifiers | `[]` | `{ "stat", "op": "add" \| "scale" \| "mul", "value" }` |
| `flags` | string[] | `[]` | `stun`, `root`, `disarm`, `silence`, `invulnerable` |
| `periodic` | array | `[]` | `[{ "every": seconds, "effects": [...] }]` |
| `on` | array | `[]` | `[{ "event": "apply" \| "expire" \| "hit" \| "hurt" \| "kill" \| "death", "chance", "effects" }]` |

Modifier stats: `max_hp`, `atk`, `def`, `res`, `attack_interval`, `move_speed`,
`block`, `sp_rate`, `damage_taken`, `damage_dealt`. Final stat value is
`(base + sum(add)) * (1 + sum(scale)) * product(mul)`. Trigger chains cap at
depth 4 so recursive buffs always terminate.

## Effects & Selectors

Each effect has `"do"` and an optional `"to"` selector (default `"self"`):

- `damage` (`amount`, `kind`, `to`) — physical `max(amt - def, amt / 20)`,
  magical `max(amt * (100 - res) / 100, amt / 20)`, true ignores both.
- `heal` (`amount`, `to`)
- `buff` (`id`, `duration`?, `stacks`?, `to`)
- `remove_buff` (`id`? / `tag`?, `to`)
- `shield` (`amount`, `to`)
- `displace` (`tiles`, `to`) — positive pushes back along route, negative pulls forward
- `summon` (`unit`, `count`?)
- `spawn` (`enemy`, `count`?)
- `gain_cost` (`amount`)
- `gain_sp` (`amount`, `to`)
- `custom` (`name`, `params`, `to`)

Amounts can be a flat number or `{ "flat", "atk", "max_hp", "hp", "target_max_hp", "target_hp" }`.

Selectors can be `"self"`, `"target"`, `"trigger"`, `"range"`, `"all"`, or an
object `{ "scope", "side", "radius", "filter", "order", "limit" }`.

## Levels, Replays & Build-Order Plans

Levels specify `map` (`legend`, `rows`, optional `teleports`), `routes`
(`move` + `points` with optional `wait`), `waves` (`delay`, `fragments` →
`actions` with `enemy`/`route`/`count`/`interval` or weighted `choose` and
optional `condition`), `start_cost`, `max_cost`, `cost_regen`, `life_points`,
optional `deploy_limit`, `time_limit`, and `suggested_squad`.

Replays (`replays/<id>.json`) record `format: 1`, `pack`, `level`, `squad`,
`seed`, timestamped `commands`, and expected `result` (`outcome`, `ticks`,
`lives`, `event_count`, `event_hash`). Verify every replay in a pack with:

```bash
cargo run --release -p arklike-cli -- verify-all packs/starter
```
