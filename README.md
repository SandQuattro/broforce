# Broforce-like (`broforce-rs`)

An exact from-scratch rewrite of Broforce in **Rust + Bevy `0.20.1`** for macOS (Apple Silicon / Metal) using locally extracted original prefabs, sprites, level data, and audio from `/Applications/Broforce.app` (OpenMW model — original game files are gitignored and never committed).

## Current State

- **Multi-level campaign (`WM_Intro`, Missions 1–4):** playable `Level1a` (Jungle Insertion), `Level1` (Bridge Ambush), `Level2b` (Fortress Ascent), and `Level2` (Iron Stronghold) extracted directly from the original `Campaign`/`MapData`/`TriggerInfo` binary assets (`scripts/extract_campaigns.py`). Includes patriotic Main Menu (`BROFORCE` logo, waving US flag, mission & 48-bro selectors, `music_menu.wav`), Pause Menu (`Esc`), byte-for-byte verified `Level1a` (`make verify-level`), dynamic `Map.FindStartLocation` truck/camera placement, `HeroTransport` intro with jagged horizontal swipe + speed-lines, cages + Hobro rescue + 3.55 s waving-flag cutscenes, checkpoints, Satan (`PureEvil`) boss fight, and extraction helicopter finale (`AREA LIBERATED` -> next mission progression with live `TIME | KILLS | BROS RESCUED` summary).
- **Scripted `TriggerManager` (`src/triggers.rs`):** executes extracted `Area`, `OnScreen`, and `Time` triggers driving `Collapse`, `Burn`, `Explosion`, `SpawnMooks` (with parachute drops), `Bombardment`, `CameraMove`, and `LevelEvent` actions (e.g. the burning/collapsing bridge ambush on `Level1` and timed enemy drops on `Level2b`/`Level2`).
- **Destructible world, enemies & environmental chaos:** circular explosion carving, bullet & knife melee terrain erosion with wall-graze chipping, passable dark collapsed backwalls, domino-collapsing wooden bridges, step-on `FallingBlock` slabs, indestructible `Steel`, `Tyre` & `Roof` blocks, flying `PropaneRocket` barrels, chain-detonating normal/oil/propane barrels, spreading `FirePatch` ground fires, blast-swaying jungle palms & bushes (`TreeFoliage.Shake`/`Update`), plus expanded enemies (`Mook`, sprinting/exploding `MookSuicide`, armored `MookBigGuy`, and `MookParachute` drops).
- **All 48 playable bros (`0..47`) audited against `Assembly-CSharp.dll`:** cycle live with `Tab` or launch directly with `BF_BRO=<id>` / `BF_LEVEL=<0..3|slug>`. Every bro uses extracted body/gun/HUD/projectile/special sheets and faithful C# primary/special mechanics, cadences, recoil, shell casings, smoke/plasma trails, bullet deflection, charge attacks, reloads, and unique specials (including Bro in Black's `NoisyCricket` cyan sine beam + blue plasma blast + fullscreen `Quick Distortion Wobble` space-warp WGSL shader, Brominator & Bro Caesar spin-up miniguns, Brobocop's targeting lock-on system, BroDredd's 360°-steerable `RemoteRocket`, Cherry's mid-air downward hover gun, Brocketeer's jetpack hover, Indiana's whip + `.44 Magnum`, Ash's Boomstick reload + Chainsaw Rampage, Dirty Brory's 6-shot `.44 Magnum`, Burt Brommer's `.50 cal` Elephant Gun, and Lee Broxmas's 12-knife fan).
- **Gore, VFX & Audio:** physics corpses that fall when floors break and gib into flying flesh chunks & blood droplets on high-speed impact or blasts, trauma screen shake, hitstop, fullscreen radial space-warp post-processing (`assets/shaders/distortion.wgsl`), reactive HUD portraits + offscreen `+1` rescue indicator, and 39 extracted original WAV SFX clips + dynamic action/boss/victory music & heli loop.

## Controls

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

## Stack

- macOS / Apple Silicon (Metal)
- Rust: toolchain channel from `rust-toolchain.toml` (`1.100.0`), edition 2024
- Bevy `0.20.1` (`Cargo.toml`, `Cargo.lock`)
- Extractors: `uv run --with UnityPy --with Pillow python3 scripts/...`

## Commands

```bash
make extract-assets  # extract assets/local (sprites, audio, WM_Intro levels) from /Applications/Broforce.app
make extract-all     # dump ALL original Texture2D/AudioClip/TextAsset + manifest.json to assets/local/all/
make decompile       # decompile Assembly-CSharp.dll into gitignored assets/local/decompiled/ (ilspycmd)
make verify-level    # byte-for-byte verification of Level1a world against the original TextAsset
make compare         # capture the live original via MCP and pixel-compare against our Level1a frame
make check           # cargo fmt --check + clippy -D warnings + cargo test --locked
make build           # release build
make run             # build release and run ./target/release/broforce-rs
```

## Layout

- `src/main.rs` — Bevy app setup, system chains, camera (`DefaultHalfWidth = 227`), fullscreen distortion plugin, offscreen capture hooks (`BF_SCREENSHOT`, `BF_CAM`, `BF_LEVEL`, `BF_BRO`, `BF_AUTO_FIRE`, `BF_AUTO_SPECIAL`).
- `src/input.rs` — unified keyboard, mouse, and gamepad input (`PlayerInput`).
- `src/level.rs` — campaign mission registry (`WM_Intro` 1–4), `LevelData` parser (`RAWFG`, `RAWBG`, `META`, `TRIGGER`/`ACTION`, doodads), and `Map.FindStartLocation` spawn/camera math.
- `src/triggers.rs` — `TriggerManager` runtime (`Area`/`OnScreen`/`Time` -> `Collapse`/`Burn`/`Explosion`/`SpawnMooks`/`Bombardment`/`CameraMove`/`LevelEvent`).
- `src/parallax.rs` — backdrop layers, exact `ParallaxFollow` math, and static swaying jungle palms.
- `src/terrain.rs` — terrain grid, swept AABB collision, prefab rendering, domino bridge collapse, `FallingBlock` slabs, `Steel`/`PropaneBarrel`/`Tyre`/`Roof` blocks, and overhead crumble.
- `src/player.rs` — all 48 bros: movement, variable jump height, ladder-top hop & one-way platforms, knife wall-climb, primary weapons, recoil, bullets, grenades, and unique specials.
- `src/doodads.rs` — cages, checkpoints/flags, Mooks (`Regular`, `MookSuicide`, `MookBigGuy`, `MookParachute`), flying `PropaneRocket`s, falling/gibbing corpses, Satan boss AI, `FallingBlock` crushing, and spreading `FirePatch`es.
- `src/vfx.rs` & `assets/shaders/distortion.wgsl` — explosions, smoke/plasma/beam VFX, gore particles, screen shake, hitstop, swaying foliage, and fullscreen space-warp shockwave shader.
- `src/audio.rs` — 39 original WAV SFX with debounce + dynamic music controller.
- `src/menu.rs`, `src/hud.rs`, `src/intro.rs`, `src/cutscene.rs`, `src/extraction.rs`, `src/flow.rs` — Main Menu (mission & bro selectors), Pause Menu, MissionStats, HUD, truck intro + swipe/speed-lines, 3.55 s waving-flag bro cutscenes, extraction helicopter + next-mission progression, and mission fail/restart loop.
- `src/assets/` — `BRGA` loader and generated prefab tables (`bro_defs.rs`, `level1_prefabs.rs`, `terrain_*.rs`).
