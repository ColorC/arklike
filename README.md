# arklike

> **中文简介**：`arklike` 是一个用 Rust 编写的确定性网格塔防核心（`crates/core`），并附带同人、非商业的明日方舟规则模组（`mods/arknights`，需用户自备完整游戏数据，仓库不含任何官方游戏美术、音频、模型或数据包）。架构参考 OpenMW / OpenRA：核心保持版权中立，规则差异通过 8 个可替换插槽挂入同一条战斗主循环；自带原创 `starter` 内容包、`examples/mini` 迷你数据，以及原创 CC BY 4.0 准二次元 Q 版角色立绘（`web/assets/`，AI 辅助生成），无需外部数据包即可在命令行和浏览器中实时运行。当前 459 场内部回归零漂移，6 局实机基准首处不一致位于全局 13%–35% 处，对齐度与性能仍在持续优化中。

**An Arknights-like grid tower-defense core in Rust, with a fan-made Arknights rule mod (bring your own game data).**

---

## What It Is & Relationship to Arknights

`arklike` follows the **OpenMW** (open-source engine, bring your own data) and **OpenRA** (shared core + game mods in one workspace) pattern:

1. **Core (`crates/core`, crate `arklike-core`, library `td_core`)** — A copyright-neutral, zero-I/O, `#![forbid(unsafe_code)]` deterministic simulation engine with **one unified 8-phase battle loop** (`td_core::engine`), Q32.32 fixed-point math (`fp`), 55-state subtractive RNG (`rng`), 4-layer attribute folding (`attributes`), generic buff stacking/override (`buff`), flow-field & waypoint smoothing (`path_field`, `route`), and **eight pluggable mechanism slots** (`td_core::slots::RulePolicies`) backed by clean, straightforward defaults (`SimpleRules`).
2. **Fan-Made Rule Mod (`mods/arknights`, crate `arklike-arknights`, library `ak_rules`)** — Implements all eight mechanism slots, Arknights-compatible numerical systems, and a `gamedata` table adapter on top of `td_core::engine` (no second battle loop). Ships with a 100% original bundled mini dataset (`mods/arknights/examples/mini/`) so you can run live battles out of the box without any external game files.
3. **Browser Demo & Original Sprites (`web/`, `web/assets/`)** — Includes 28 original cel-shaded 1:2 chibi sprites (11 starter units, 8 starter enemies, 5 mini operators, 4 mini enemies) licensed under **CC BY 4.0** (created with AI assistance via `gpt-image-2.5-sunburst`), paired with procedural animation (breathing, attack lunge, hit-flash, death fade), flat-shaded tactical tiles, and a crisp cel-style WebGL/GLSL VFX overlay. To attach your own 2D sprites, skeletal rigs, or particle effects, see [`docs/ART_INTEGRATION.md`](docs/ART_INTEGRATION.md).

## Repository Layout

| Path | Package / Lib | Purpose |
|---|---|---|
| `crates/core` | `arklike-core` (`td_core`) | Single deterministic battle loop, 8 pluggable mechanism slots (`SimpleRules`, `RulesBox`), and standalone JSON content-pack runner (`pack`). |
| `crates/cli` | `arklike-cli` (`td-cli`) | CLI to validate packs, run battles, record/verify replays, benchmark, bundle for web, and (with `--features arknights`) run/verify rule-mod battles. |
| `crates/wasm` | `arklike-wasm` (`td_wasm`) | Minimal 4-function C-ABI WebAssembly bridge (`gt_alloc`/`gt_free`/`gt_call`/`gt_result_len`) for browsers and Node.js. |
| `packs/starter` | — | 100% original starter content pack (5 levels, 10 tiles, 8 enemies, 11 units, 14 skills, 15 buffs, 5 verified replays). |
| `mods/arknights` | `arklike-arknights` (`ak_rules`) | Fan-made Arknights rule mod (zero official art/audio/models), numerical rule tables (`data/`), and original mini example dataset (`examples/mini/`). |
| `web/` | — | Browser demo with original CC BY 4.0 cel-shaded chibi sprites (`web/assets/`, AI-assisted) + crisp WebGL GLSL VFX: Starter Pack (live WASM), Rule-Mod Mini Example (live WASM), and pre-recorded sample replay. |
| `docs/` | — | [Architecture](docs/ARCHITECTURE.md), [Slots & Extending](docs/SLOTS_AND_EXTENDING.md), [Content Pack Format](docs/CONTENT_FORMAT.md), [Bring Your Own Data](docs/BRING_YOUR_OWN_DATA.md), [Art Integration](docs/ART_INTEGRATION.md). |

---

## 3-Minute Quick Start (Core + Starter Pack)

No external game files required:

```bash
# 1. Run core, CLI, and WASM tests
cargo test -p arklike-core -p arklike-cli -p arklike-wasm

# 2. Validate, auto-play, and verify all 5 shipped starter replays
cargo run --release -p arklike-cli -- validate packs/starter
cargo run --release -p arklike-cli -- run packs/starter --level twin-lanes --auto
cargo run --release -p arklike-cli -- verify-all packs/starter

# 3. Build WebAssembly + starter bundle and launch the browser demo
./scripts/build-web.sh          # or ./scripts/build-web.ps1 on Windows
python3 -m http.server -d web 8080
# Open http://127.0.0.1:8080/
```

---

## Run the Arknights Rule Mod Without External Data (`examples/mini`)

`mods/arknights/examples/mini/` contains 100% original operators, enemies (including flying drones and a boss), and two stages in the same JSON table layout used by the rule loader:

```bash
# List bundled mini stages and squad
cargo run --profile fastrel -p arklike-cli --features arknights -- rules-list

# Run a live battle, record a replay, and verify deterministic SHA-256 reproduction
cargo run --profile fastrel -p arklike-cli --features arknights -- rules-run --level mini_outpost --out mini_outpost.replay.json
cargo run --profile fastrel -p arklike-cli --features arknights -- rules-verify mini_outpost.replay.json

# Verify explicitly from disk via --data
cargo run --profile fastrel -p arklike-cli --features arknights -- rules-verify \
  --data mods/arknights/examples/mini \
  mods/arknights/examples/mini/replays/mini_outpost.json

# Run unit tests (including mini_demo live battle checks) and Node.js WASM checks
cargo test --workspace
node web/test-wasm.mjs
```

In the browser demo (`http://127.0.0.1:8080/`), select **Rule-Pack 示例（自带原创数据，实时）** in the top Pack dropdown to play the live WebAssembly build of `mods/arknights` with zero external data. The WASM binary only embeds `examples/mini/`; click **Load Data Dir** in the toolbar to load your own local `gamedata/` (and optional `mods/arknights/data/`) directory directly in the browser without uploading anything.

> **Source-Only Repository & GitHub Pages**: Compiled `.wasm` binaries and `web/starter.bundle.json` are excluded from Git (`.gitignore`). Build them locally with `./scripts/build-web.sh` (or `./scripts/build-web.ps1` on Windows); pushes to `main` also trigger [`.github/workflows/pages.yml`](.github/workflows/pages.yml) to build and deploy the browser demo (Starter Pack + Rule-Mod Mini Example) to GitHub Pages.

---

## Bring Your Own Game Data (Real Arknights Stages)

To simulate official Arknights stages, point `mods/arknights` (`ak_rules::data::GameData::load` or `--data <dir>`) to your own legally obtained `gamedata` directory containing `buff_table.json`, `excel/{character,skill,range,enemy_handbook}_table.json`, and `levels/`.

See **[`docs/BRING_YOUR_OWN_DATA.md`](docs/BRING_YOUR_OWN_DATA.md)** for the full directory layout, Rust `Battle` / `Session` usage example, and CLI workflow.

---

## Swapping the Eight Mechanism Slots

All domain-specific rules plug into `td_core::engine` through eight traits aggregated by `td_core::slots::RulePolicies`:

`PhasePolicy` · `AttackTimingPolicy` · `BlockPolicy` · `SpChargePolicy` · `TargetingPolicy` · `SteeringPolicy` · `FacingPolicy` · `RouteSmoothingPolicy`

Pass any custom `RulePolicies` bundle to `Battle::with_rules` via `RulesBox`:

```rust
use td_core::pack::prelude::*;
use td_core::slots::{RulesBox, SimpleRules};

let rules = RulesBox::new(SimpleRules::default()); // or your own impl RulePolicies
let battle = Battle::with_rules(pack, config, Registry::new(), rules)?;
```

See **[`docs/SLOTS_AND_EXTENDING.md`](docs/SLOTS_AND_EXTENDING.md)** for a complete slot-override walkthrough, custom effect/behavior `Registry` hooks, and implementing `BattleDriver` for a full rule mod.

---

## Alignment & Performance Status

This release is an engineering snapshot; **both simulation alignment and runtime performance remain under active optimization**:

- **Internal determinism & split regression**: **459 battles** (453 scenario suite + 6 real-client benchmark replays) run with **0 frame/hash drift** across the `arklike-core` + `arklike-arknights` split.
- **Real-client alignment benchmark**: Across the 6-battle real-client benchmark (4 mainline stages + 2 Integrated Strategies stages), the earliest wide-tolerance divergence currently occurs at **13%–35% of full battle length** (for example, mainline 3-8 reaches 34.9% before first divergence and matches final win / 63 kills / 0 leaks with 0 refused mechanisms).
- **Performance**: Native Rust runs representative mainline stages at ~8,000+ ticks/s (~0.8 s per full 225 s stage in `fastrel`); further optimization for batch search and WebAssembly footprint is ongoing.

---

## Licensing & Disclaimer

- **Core, CLI, WASM, starter pack, web demo, and original source code** (`crates/`, `packs/starter/`, `web/`, `mods/arknights/src/`, `mods/arknights/examples/mini/`): dual-licensed under **MIT OR Apache-2.0** ([`LICENSE-MIT`](LICENSE-MIT), [`LICENSE-APACHE`](LICENSE-APACHE)).
- **Original 2D Sprites (`web/assets/`)**: licensed under **CC BY 4.0** ([`web/assets/LICENSE-CC-BY-4.0.txt`](web/assets/LICENSE-CC-BY-4.0.txt)). These 28 cel-shaded chibi character/enemy sprites for the starter pack and mini example were created specifically for this project with AI assistance (`gpt-image-2.5-sunburst`).
- **Fan-Made Mod Notice (`mods/arknights`)**: `mods/arknights` is a non-commercial fan project unaffiliated with **Hypergryph**, **Studio Montagne**, or **Yostar**. Numerical/structural tables in `mods/arknights/data/` and text-matching fragments in `mods/arknights/src/` are included solely for interoperability with user-supplied game data; all rights to game names, values, and text belong to their respective owners. This repository does **not** distribute official game artwork, audio, 3D models, animations, or complete game data archives. See **[`mods/arknights/NOTICE.md`](mods/arknights/NOTICE.md)**.
