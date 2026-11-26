# Generic Art, Animation & VFX Integration Guide

`td_core` is strictly headless and asset-free: it never loads textures, meshes,
skeleton rigs, shaders, or audio files. The built-in browser demo (`web/`) uses
procedural restroom/elevator-sign pictograms and a generic WebGL/GLSL overlay
specifically so the repository ships with zero art assets.

This guide describes the **generic, engine-agnostic pattern** for attaching your
own 2D sprites, skeletal animations (e.g. Spine / DragonBones / bone rigs),
particle effects, shaders, and audio to any simulation running on `td_core`.

---

## 1. Separation Between Simulation & Presentation

Drive the simulation on a fixed tick step (30 ticks/s by default) and keep all
visual state in a thin presentation layer:

```text
Fixed Simulation Loop (td_core / WASM)        Presentation Layer (Canvas / WebGL / Godot / Unity / Bevy)
--------------------------------------        ----------------------------------------------------------
1. Apply player Command(s)              <---  UI clicks / hotkeys -> Deploy / Retreat / Skill
2. step() N times (fixed dt = 1/30 s)
3. view() -> BattleView (read-only)     --->  Sync entity transforms, HP/SP bars, facing, active buffs
4. take_events() -> Vec<EventRecord>    --->  Trigger one-shot animation clips, VFX, floating text, SFX
5. Render with interpolation alpha      --->  lerp(prev_pos, curr_pos, alpha) at 60/120/144 Hz
```

Key rules:

- **Never feed animation or render timing back into the simulation.** Combat hit
  times, cooldowns, and deaths are owned exclusively by `td_core` ticks.
- **Cache previous positions per entity ID** (`prev_pos[id] -> curr_pos[id]`) so
  moving entities and projectiles glide smoothly at arbitrary display refresh
  rates using `alpha = accumulator / tick_duration`.

---

## 2. Coordinate Projection & Depth Sorting

`MapView` provides grid dimensions (`width`, `height`), tile types (`tiles`,
`deploy`, `walkable`), and smoothed route polylines (`routes`). `EntityView`
reports continuous tile-space coordinates `pos: [x, y]`, discrete tile
`tile: [tx, ty]`, facing `dir` (`right` / `down` / `left` / `up`), and
`flying: bool`.

To map tile coordinates `(x, y)` into your renderer:

- **Top-down 2D / Orthographic**: `screen_x = (x + 0.5) * tile_px`,
  `screen_y = (y + 0.5) * tile_px`.
- **Tilted / 2.5D Perspective**: place the grid on the XZ plane (`world_x = x`,
  `world_z = -y`, `world_y = tile_elevation`), tilt the camera 35°–55°, and
  billboard character sprites/rigs toward the camera.
- **Depth / Y-Sorting**: draw ground shadows first, then sort non-flying
  entities by `pos[1]` (back-to-front), and draw `flying == true` entities at an
  elevated vertical offset (`+height_offset`) in a higher render pass so aerial
  units visually pass over ground defenders.

---

## 3. Mounting Sprites & Skeletal Animations

Create an **Asset Manifest** in your frontend that maps simulation definition
IDs (`EntityView.def`, e.g. `"knight"`, `"slime"`, or a custom mod unit ID) to
your own visual assets—never hardcode asset paths inside simulation crates:

```json
{
  "units": {
    "knight": {
      "rig": "assets/rigs/knight.skel",
      "scale": 0.45,
      "sockets": { "weapon": "bone_sword_tip", "center": "bone_chest", "feet": "root" },
      "clips": {
        "idle": "Idle",
        "attack": "Attack",
        "skill": "Skill_Loop",
        "die": "Die"
      }
    }
  }
}
```

### Driving Animation States from `BattleView` + `EventRecord`

Maintain a small per-entity presentation controller (`Map<EntityId, VisualUnit>`):

1. **Horizontal Flip (`scaleX`)**:
   - Use `EntityView.dir`: face right (`scaleX = +1`) for `right`, face left
     (`scaleX = -1`) for `left`; for `up` / `down`, either switch to a back/front
     rig or keep the last horizontal facing while tilting weapon/aim vectors.
2. **Locomotion vs Idle**:
   - Ground/aerial movers whose `hypot(curr_pos - prev_pos) > 1e-4` and
     `blocked_by == 0` play the `Move` clip (scaling playback speed cleanly to
     match `speed` and game speed multiplier `1x`/`2x`/`4x`).
   - Stationary or blocked units return to `Idle`.
   - When `buffs` includes a stun/freeze flag, freeze or play a `Stun` clip.
3. **One-Shot Action Clips (`Attack`, `Skill`, `Die`)**:
   - On `Event::Attack { src, target }`: trigger the `Attack` animation on `src`
     (restart or cross-fade). If the entity's effective attack interval is
     shorter than the raw clip duration, scale clip `timeScale = clip_len / interval`
     so the visual swing completes cleanly before the next strike.
   - On `Event::SkillStarted { id, .. }`: trigger a cast intro (`Skill_Begin`)
     or switch to an active loop (`Skill_Loop`) while `skills[slot].active == true`;
     revert to `Idle` on `Event::SkillEnded`.
   - On `Event::Died { id, .. }`: keep the visual actor alive in a **graveyard
     list** for the duration of its `Die` clip (e.g. 0.4–0.8 s) even though
     `BattleView.entities` has already removed `id`.
4. **Sockets / Attachment Points**:
   - Spawn melee slash arcs and projectile origins from the attacker's `weapon`
     socket; spawn hit sparks, shields, and buff icons at the victim's `center`
     socket; anchor ground shadows and tile auras to `feet`.

---

## 4. Binding VFX, Shaders & Audio to Simulation Events

Every gameplay event is emitted once in deterministic order via `take_events()`.
Bind visual and audio effects through a declarative event router:

| Simulation Event | Suggested Visual Binding |
|---|---|
| `deployed` (`at`, `id`) | Arrival ring / ground dust burst at tile center + deploy SFX |
| `attack` (`src`, `target`) | Directional slash beam or muzzle flash from `src` weapon socket toward `target` |
| `projectile_launched` (`id`, `src`, `target`) | Spawn projectile mesh/sprite; update each frame from `BattleView.projectiles` with a ribbon/comet trail |
| `damage` (`target`, `amount`, `kind`, `killed`) | Hit flash + floating damage number + element-tinted impact ring (`physical` amber, `magical` violet, `true` white-gold); amplify burst when `killed == true` |
| `heal` (`target`, `amount`) | Rising green floating `+N` number + soft radial heal pulse |
| `skill_started` (`id`, `skill`) | Golden radial aura pulse, banner/portrait callout, skill-specific shader overlay |
| `buff_applied` / `buff_removed` | Attach or detach persistent status icons / tint overlays (slow frost, burn embers, shield bubble) |
| `died` (`id`, `team`) | Dissolve shader / death burst particles + play `Die` clip in graveyard list |
| `leaked` (`cost`) | Goal-tile warning flash + screen-edge pulse |

### Reference Implementation in This Repository

See `web/app.js` and `web/shaders.js` for a complete, self-contained example:

- `handleEvents()` in `web/app.js` subscribes to `attack`, `damage`, `heal`,
  `skill_started`, and `deployed`, translating tile coordinates to canvas pixels
  and dispatching shader primitives (`spawnSlash`, `spawnRing`, `spawnPulse`) and
  floating combat numbers.
- `ShaderVfx` in `web/shaders.js` batches up to 40 SDF effects and projectile
  trails per frame in a single WebGL fragment shader pass, with automatic
  Canvas2D fallback when WebGL is unavailable.
- Swap `drawPictogramUnit()` in `web/app.js` (or build an equivalent renderer in
  PixiJS, Three.js, Godot, Unity, or Bevy) to replace the placeholder pictograms
  with your own sprites or skeletal animations without touching a single line of
  Rust simulation code.
