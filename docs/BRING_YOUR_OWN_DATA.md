# Bringing Your Own Game Data (`mods/arknights`)

`arklike` follows the OpenMW / OpenRA model:

- **`crates/core` (`arklike-core` / `td_core`)** is a copyright-neutral,
  reusable grid tower-defense core.
- **`mods/arknights` (`arklike-arknights` / `ak_rules`)** is a fan-made rule
  mod that plugs into `td_core`'s single simulation loop and eight mechanism
  slots. It contains **zero game artwork, audio, 3D models, Spine rigs, or
  redistributed official game data archives**.

---

## 1. Running Without External Game Data (Built-in Mini Dataset)

`mods/arknights/examples/mini/` ships a 100% original mini dataset (5 original
operators, 4 original enemy types including flying drones and a boss, and 2
stages) using the same JSON table shapes as the rule loader.

When `--data` is omitted, `arklike-cli` and `arklike-wasm` automatically load
this bundled dataset:

```bash
# List bundled mini stages and squad
cargo run --profile fastrel -p arklike-cli --features arknights -- rules-list

# Run a live battle, save a replay, and verify deterministic replay reproduction
cargo run --profile fastrel -p arklike-cli --features arknights -- rules-run --level mini_outpost --out mini_outpost.replay.json
cargo run --profile fastrel -p arklike-cli --features arknights -- rules-verify mini_outpost.replay.json

# Or load the same mini dataset explicitly from disk via --data
cargo run --profile fastrel -p arklike-cli --features arknights -- rules-verify \
  --data mods/arknights/examples/mini \
  mods/arknights/examples/mini/replays/mini_outpost.json
```

---

## 2. Pointing to Your Own Arknights `gamedata` Directory

To simulate real Arknights stages, supply your own legally obtained game data
directory (for example, extracted `zh_CN/gamedata/` JSON tables). The loader
(`ak_rules::data::GameData::load`) reads the following relative paths inside
your `<gamedata-dir>`:

```text
<gamedata-dir>/
  buff_table.json
  excel/
    character_table.json
    skill_table.json
    range_table.json
    enemy_handbook_table.json
    stage_table.json             (optional, used for stage metadata)
    uniequip_table.json          (optional, operator modules)
    battle_equip_table.json      (optional, operator module stats/talents)
    roguelike_topic_table.json   (optional, Integrated Strategies relics/stages)
  levels/
    enemydata/
      enemy_database.json
    obt/
      main/
        <level_id>.json          (stage level JSON files)
      ...
```

> **Note:** `mods/arknights/examples/mini/custom_profiles.json` is only used by
> the bundled original mini example. When loading an external `<gamedata-dir>`
> without `custom_profiles.json`, the rule mod runs with strict native table
> compilation and refuses unsupported mechanisms instead of silently faking them.

---

## 3. Running Real Stages from Rust (`arklike-arknights` / `ak_rules`)

Load your local `<gamedata-dir>` and run any stage snapshot (`Snapshot`) through
the unified `td_core::engine` loop:

```rust
use std::path::Path;
use ak_rules::battle::{Battle, BattleOpts};
use ak_rules::data::GameData;
use ak_rules::event::{JsonlSink, NullSink};
use ak_rules::snapshot::Snapshot;

fn run_stage(gamedata_dir: &Path, snapshot_json: &str) -> Result<(), String> {
    let data = GameData::load(gamedata_dir)?;
    let snap: Snapshot = serde_json::from_str(snapshot_json).map_err(|e| e.to_string())?;

    // Strict mode = false logs any unimplemented mechanism into `battle.refused`;
    // strict mode = true fails immediately on the first unsupported mechanism.
    let mut battle = Battle::new_with(&data, &snap, NullSink, false, BattleOpts::default())?;
    let outcome = battle.run()?;

    println!(
        "outcome={} ticks={} killed={} escaped={} life={} refused={}",
        outcome.name(),
        battle.frame,
        battle.killed,
        battle.escaped,
        battle.life,
        battle.refused.len(),
    );
    Ok(())
}
```

For interactive stepping (deploying operators, retreating, or triggering skills
frame-by-frame rather than from a pre-scripted `Snapshot`), wrap the battle in
`ak_rules::session::Session` and feed `ak_rules::session::Operation` commands
between `Session::tick()` calls.

### Loading Local Data in the Browser (`web/`)

To keep `web/dist/td_wasm_rules.wasm` lightweight (< 20 MB), the WebAssembly build
disables `embedded-data` and only bundles `mods/arknights/examples/mini/`. In the
browser demo (`web/index.html`), click **Load Data Dir** to select your local
`gamedata/` directory (or a folder containing both `gamedata/` and `mods/arknights/data/`).
Files are read locally in the browser and passed directly to the WASM instance via
`ak_load_data` / `ak_load_rule_data` with zero network upload.

---

## 4. What Is NOT Included in This Repository

- No official game artwork, sprites, UI textures, icons, or illustrations.
- No audio, voice lines, or music.
- No Spine skeletal rigs, 3D models, or Unity AssetBundles.
- No complete official `gamedata` archives (`character_table.json`,
  `skill_table.json`, `enemy_database.json`, stage `levels/*.json`, etc.).

See [`mods/arknights/NOTICE.md`](../mods/arknights/NOTICE.md) for licensing and
non-commercial fan-project terms.
