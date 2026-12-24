# Broforce-like (`broforce-rs`)

An exact from-scratch rewrite of Broforce in **Rust + Bevy `0.20.1`** for macOS (Apple Silicon / Metal) using locally extracted original prefabs, sprites, level data, and audio from `/Applications/Broforce.app` (OpenMW model — original game files are gitignored and never committed).

## Current State

- **Mission 1 (`Level1a`) 1-to-1 parity:** patriotic Main Menu (`BROFORCE` logo, waving US flag, 48-bro selector, `music_menu.wav`), Pause Menu (`Esc`), byte-for-byte verified `RAWFG`/`RAWBG` grid and all 121 doodads, exact `ParallaxFollow` jungle backdrop, `HeroTransport` opening truck intro with `Fader.FadeHorizontalSwipe` jagged curtain + horizontal speed-lines + announcer go clips, cages + Hobro rescue + full 3.55 s keyframed `BroIntroRoot` waving-flag cutscenes, 3 checkpoints with raising 33-frame flags, Mook squads, Satan (`PureEvil`) rooftop boss fight, and extraction helicopter finale (`AREA LIBERATED` with live `TIME | KILLS | BROS RESCUED` summary).
- **Destructible world & environmental chaos:** circular explosion carving, bullet & knife melee terrain erosion with wall-graze chipping, passable dark collapsed backwalls, domino-collapsing wooden bridges, delayed overhead ceiling crumble spawning physical `FallingBlock` chunks that crush enemies/cages below, chain-detonating normal/oil/propane barrels, spreading `FirePatch` ground fires that ignite Mooks and burn through wooden bridges, and blast-swaying jungle palms & bushes (`TreeFoliage.Shake`/`Update`).
- **All 48 playable bros (`0..47`) audited against `Assembly-CSharp.dll`:** cycle live with `Tab` or launch directly with `BF_BRO=<id>`. Every bro uses extracted body/gun/HUD/projectile/special sheets and faithful C# primary/special mechanics, cadences, recoil, shell casings, smoke/plasma trails, bullet deflection, charge attacks, reloads, and unique specials (including Bro in Black's `NoisyCricket` cyan sine beam + blue plasma blast + fullscreen `Quick Distortion Wobble` space-warp WGSL shader, Brominator & Bro Caesar spin-up miniguns, Brobocop's targeting lock-on system, BroDredd's 360°-steerable `RemoteRocket`, Cherry's mid-air downward hover gun, Brocketeer's jetpack hover, Indiana's whip + `.44 Magnum`, Ash's Boomstick reload + Chainsaw Rampage, Dirty Brory's 6-shot `.44 Magnum`, Burt Brommer's `.50 cal` Elephant Gun, and Lee Broxmas's 12-knife fan).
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
make extract-assets  # extract assets/local from /Applications/Broforce.app (gitignored)
make extract-all     # dump ALL original Texture2D/AudioClip/TextAsset + manifest.json to assets/local/all/
make verify-level    # byte-for-byte verification of Level1a world against the original TextAsset
make compare         # capture the live original via MCP and pixel-compare against our Level1a frame
make check           # cargo fmt --check + clippy -D warnings + cargo test --locked
make build           # release build
make run             # build release and run ./target/release/broforce-rs
```

## Layout

- `src/main.rs` — Bevy app setup, system chains, camera (`DefaultHalfWidth = 227`), fullscreen distortion plugin, offscreen capture hooks (`BF_SCREENSHOT`, `BF_CAM`, `BF_BRO`, `BF_AUTO_FIRE`, `BF_AUTO_SPECIAL`).
- `src/input.rs` — unified keyboard, mouse, and gamepad input (`PlayerInput`).
- `src/level.rs` — parser for `assets/local/levels/level1a.full` (`RAWFG`, `RAWBG`, 121 doodads).
- `src/parallax.rs` — backdrop layers, exact `ParallaxFollow` math, and static swaying jungle palms.
- `src/terrain.rs` — terrain grid, swept AABB collision, prefab rendering, domino bridge collapse, overhead crumble & `FallingBlock`.
- `src/player.rs` — all 48 bros: movement, knife wall-climb, primary weapons, recoil, bullets, grenades, and unique specials.
- `src/doodads.rs` — cages, checkpoints/flags, Mooks, falling/gibbing corpses, Satan boss AI, `FallingBlock` crushing, and spreading `FirePatch`es.
- `src/vfx.rs` & `assets/shaders/distortion.wgsl` — explosions, smoke/plasma/beam VFX, gore particles, screen shake, hitstop, swaying foliage, and fullscreen space-warp shockwave shader.
- `src/audio.rs` — 39 original WAV SFX with debounce + dynamic music controller.
- `src/menu.rs`, `src/hud.rs`, `src/intro.rs`, `src/cutscene.rs`, `src/extraction.rs`, `src/flow.rs` — Main Menu, Pause Menu, MissionStats, HUD, truck intro + swipe/speed-lines, 3.55 s waving-flag bro cutscenes, extraction helicopter, and mission fail/restart loop.
- `src/assets/` — `BRGA` loader and generated prefab tables (`bro_defs.rs`, `level1_prefabs.rs`, `terrain_*.rs`).
