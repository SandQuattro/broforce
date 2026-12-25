# broforce-rs

**Broforce rebuilt from scratch in Rust + Bevy `0.20.1` for Apple Silicon.**

Blow holes through jungle cliffs, collapse wooden bridges in domino chains, and drop iron cages onto enemy squads. Liberate four full campaign missions with all **48 playable bros**, running natively on Metal.

Every sprite, prefab, sound effect, and binary mission map extracts locally from your own copy of `/Applications/Broforce.app` into gitignored `assets/local/` (OpenMW model). No original game files live in this repository.

## Quick Start

Requires macOS (Apple Silicon), Rust (`1.100.0` via `rust-toolchain.toml`), `uv`, and a local install of `/Applications/Broforce.app`.

```bash
make extract-assets  # pull sprites, 473+ WAV clips, and WM_Intro missions into assets/local/
make run             # build release and launch ./target/release/broforce-rs
```

Jump straight to any mission or bro from the terminal:

```bash
BF_LEVEL=1 BF_BRO=8 ./target/release/broforce-rs   # Bridge Ambush as Bro in Black
```

## What's Playable Today

### Four Campaign Missions (`WM_Intro`)

Parsed directly from the original binary `Campaign` and `MapData` files, with **Mission 1 (`Level1a`) verified byte-for-byte** against `/Applications/Broforce.app`:

| # | Mission | Slug (`BF_LEVEL`) | Highlights |
|---|---|---|---|
| 1 | **Jungle Insertion** | `0` / `level1a` | Opening truck drop, bridge assault, fortress climb, rooftop Satan finale |
| 2 | **Bridge Ambush** | `1` / `level1` | Scripted `Area` trigger ignites and collapses the main bridge in real time |
| 3 | **Fortress Ascent** | `2` / `level2b` | Vertical `96×128` tower climb, suicide bombers, parachute reinforcements |
| 4 | **Iron Stronghold** | `3` / `level2` | Underground brick bunker, propane tanks, multi-tier cages and patrols |

### All 48 Bros — 1-to-1 Parity Against `Assembly-CSharp.dll`

Every bro (`0..47`) ships with a dedicated module in `src/player/bros/`, original body/gun/extra/portrait/projectile/special sprites, and verified C# + serialized Unity prefab behavior (primary, special, custom melee, passives, and animations). Cycle bros live with `Tab` or pick them in the Main Menu:

- **Signature primaries:** Spin up Brominator and Bro Caesar's miniguns, warp the screen with Bro in Black's `NoisyCricket` beam and WGSL shockwave shader, cook Broddock's grenades, or charge Brodator's spear and Bronan's broadsword. Fire Dirty Brory's staged-reload `.44 Magnum`, Burt Brommer's piercing `.50 cal` Elephant Gun, Ash's Boomstick, Indiana's grappling whip, and Cherry's hover gun.
- **Unique specials:** Call in and pilot Tank Bro's dual-weapon tank, steer BroDredd's `RemoteRocket` and Bronnar Jensen's RC bomb car, cycle Double Bro Seven's 4 ammo-selected spy gadgets, or serenade Mooks with Desperabro's mariachi band. Lock onto squads with Brobocop and Burt Brommer's guided shots, unleash Ash's Chainsaw Rampage, raise zombie allies with Broniversal Soldier, and teleport-frag with Seth Brondle, Snake Broskin, Broden, and The Brofessional.

### Destructible Chaos & Movement Parity

- **Terrain physics:** Explosion carving, bullet and knife erosion with wall-graze chipping, passable dark collapsed backwalls, domino-collapsing bridges, overhead ceiling crumble, and step-on `FallingBlock` slabs.
- **No floating props:** Ground tiles beneath checkpoints convert into indestructible riveted `Steel` on collapse. Unsupported 2×2 cages drop under gravity, crush enemies below, and shatter open on impact to free the Hobro. Trees, bushes, skull stakes, crates, and stacked scaffolding break into native wood, metal, and foliage shrapnel.
- **Fire, barrels & gore:** Normal, oil, and propane barrels chain-detonate and launch flying `PropaneRocket`s. Spreading `FirePatch` flames ignite troopers, jungle palms sway from blasts, and falling corpses gib into flesh chunks and blood drops.
- **Tight platforming:** Variable hold-to-jump height, knife wall-climb, ladder-top exit hop with one-way ladder tops, and one-way roof and tailgate colliders on the intro truck.

### Enemies, Triggers & Full Mission Loop

- **Scripted triggers:** `Area`, `OnScreen`, and `Time` triggers execute collapses, fires, explosions, parachute drops, bombardments, and scripted camera pans.
- **Enemy roster:** Patrolling and panicking `Mook`s, sprinting/exploding `MookSuicide` bombers, armored `MookBigGuy` bruisers, and `MookParachute` drops.
- **Authentic Satan (`PureEvil`):** This unarmed comic villain blocks the final checkpoint and laughs maniacally on sight. When hit, he flees in panic and dies in his 22-frame demonic disintegration animation.
- **Presentation, saves & audio:** Includes a waving-flag Main Menu (`MODE: NORMAL / HARD / IRONBRO`, live `VOLUME`, `[LIBERATED]` mission markers, and `CONTROLS` key rebinding), Pause Menu (`Esc`), persistent disk saves (`progress.json`), horizontal intro wipe with speed-lines, and 3.55 s bro rescue cutscenes. A reactive HUD portrait, `+1` offscreen cage indicator, authentic `LevelOverScreen` `AREA LIBERATED` finale (flag-masked 3D title, torn comic edges, Mook/Satan kill icons, crimson clock, `UnlockDisplay` progress bar, and `P1` pixel flag), 48/48 announcer voiceovers, per-bro `SoundHolder` + `SoundHolderVoice` banks, and 473+ original WAV clips complete the loop.

## Controls

All keyboard bindings are rebindable in-game via **Main Menu / Pause → `CONTROLS`** (persisted automatically to `progress.json` with conflict swapping and `RESET DEFAULTS`). Default bindings:

| Action | Keyboard | Gamepad |
|---|---|---|
| Move / duck / ladder | `←/→/↑/↓` or `WASD` | Left Stick / D-Pad |
| Jump / wall-jump / wall-climb / jetpack | `Space` / `↑` / `W` / `C` / `K` | South (`A` / `×`) |
| Fire | `Z` / `J` / LMB | West (`X` / `□`) / R2 |
| Special | `X` / `L` | East (`B` / `○`) |
| Knife melee | `V` / `F` / `U` / RMB | North (`Y` / `△`) / R1 |
| Cycle bro (debug) | `Tab` | — |
| Pause / Menu | `Esc` | Start |
| Respawn at checkpoint | `R` | Select |

## Commands

```bash
make extract-assets  # extract sprites, audio WAVs, and WM_Intro missions from Broforce.app
make extract-all     # dump the full Texture2D/AudioClip/TextAsset catalog into assets/local/all/
make decompile       # decompile Assembly-CSharp.dll into assets/local/decompiled/ (ilspycmd)
make verify-level    # byte-for-byte check of Level1a against the original TextAsset
make compare         # pixel-compare our Level1a start frame against the live original via MCP
make check           # cargo fmt --check + clippy -D warnings + 290 unit/e2e tests
make build           # release build
make run             # build release and launch ./target/release/broforce-rs
```

## Why This 2D Platformer Core Shines

Beyond Broforce parity, the repository doubles as a battle-tested 2D action-platformer core in Rust + Bevy:

- **Deterministic tile physics (`src/terrain.rs`, `src/player/movement.rs`):** Custom swept AABB collision without heavy physics-engine jitter — no tunneling through thin floors, one-way platforms, ladders, wall-drag/wall-climb, coyote time, jump buffering, and variable hold-to-jump arcs.
- **Full environmental destructibility & juice (`src/doodads.rs`, `src/vfx.rs`):** 256-mask broken-backwall autotiling, bullet tunnel carving, domino bridge collapses, delayed overhead ceiling crumbles, crushing falling blocks/cages, spreading `FirePatch` flames, blast-swaying foliage, gore ballistics, hitstop, trauma screen shake, and a fullscreen WGSL shockwave distortion shader (`assets/shaders/distortion.wgsl`).
- **Modular hero & mission architecture (`src/player/bros/`, `src/level.rs`, `src/triggers.rs`):** Levels, scripted triggers, camera, parallax, cutscenes, HUD, and audio are decoupled from any single map, while deep hero mechanics (pendulum whip, camera-guided rockets, sticky Mook dynamite, Matrix bullet-return orbs, 4-way air-dash) live in clean per-bro modules.
- **Fast automated verification:** 290 headless e2e tests run in ~2 s alongside offscreen Metal screenshot captures (`BF_SCREENSHOT` / `BF_CAM`) for instant physics and visual regression checks.

## Architecture

- **Core loop & world:** `src/main.rs` (Bevy app, system chains, offscreen capture hooks), `src/input.rs`, `src/save.rs` (persistent campaign progress, volume, modes, and key bindings), `src/level.rs` (campaign registry and binary-extracted `.full` parser), `src/triggers.rs` (`TriggerManager`), `src/parallax.rs`, `src/terrain.rs`.
- **Combat & AI:** `src/player/` (`mod.rs`, `movement.rs`, `weapons.rs`, `specials.rs`, `update.rs`, dedicated `bros/*.rs` modules, and `tests/*.rs`), `src/doodads.rs` (cages, checkpoints, Mooks, Satan, corpses, fire, falling blocks).
- **VFX, audio & UI:** `src/vfx.rs` + `assets/shaders/distortion.wgsl`, `src/audio.rs`, `src/menu.rs`, `src/hud.rs`, `src/intro.rs`, `src/cutscene.rs`, `src/extraction.rs`, `src/flow.rs`.
- **Assets & scripts:** `src/assets/` (`BRGA` loader + generated prefab tables) and `scripts/` (UnityPy extractors and byte-for-byte level verifier).
