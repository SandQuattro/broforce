# Broforce-like (`broforce-rs`)

An exact from-scratch rewrite of Broforce in **Rust + Bevy `0.20.1`** for macOS (Apple Silicon / Metal) using locally extracted original prefabs from `Broforce.app` (OpenMW model — original assets are never committed to git).

## Current State
- **`Level1a` backdrop 1-to-1:** sky, scatter clouds, all doodads 15–20/41, and the exact `ParallaxFollow` formula from `Assembly-CSharp.dll`.
- **`Level1a` terrain 1-to-1, no placeholders:** dirt (`DirtBlock.ShowForeground`), stone/brick (`BrickBlock.ShowForeground`, 256-mask `ShowBrokenBackground`), 2×2 `BrickBlockBig`, caves (`CaveRock`/`CaveEarth`), `RAWBG` backwalls, bridge (deck/railings/hanging bits following `BridgeWithGirders`/`OffsetSprite` rules), opening `Truck` from `HeroTransport` (frame 10, position `(80, 168)`), ladders (4 top variants), trees, barrels, and doors.
- **Terrain destructibility:** explosions carve destructible foreground cells in a circle (`destroy_terrain_circle_with_barrels`; ladders `raw == 6` excluded, bridges now carve too), cleared barrel cells (`raw == 16`) use `barrel_variants` (same column-major counter order as `Map.PlaceGround`: 0 normal, 1 oil, 2 propane) to spawn `BarrelExplosion` after a 0.15 s fuse — normal 48 px / 25, propane 64 px / 25, oil 48 px / 25 + 3 lingering fire ticks (chain reactions); `rebuild_terrain` re-renders all terrain/doodad pieces with updated neighbor masks, and `RestartLevel` restores the original level grid.
- **Level start intro:** `HeroTransport` truck enters from `targetX-24` (56→80) with 0.0667 s frame toggling, releases the bro from the truck with jump velocity `(60, 360+Rand*70)`, then plays an `Announcer` go clip (`go`/`lets go`/`go go go`).
- **`Level1a` gameplay doodads:** 2 cages (`Cage`, breakable by bullets or contact: bars disappear, Hobro frees and plays the `RescueBro` rope-break/spawn animation when the hero is within 12 px, then grants +1 life, swaps to the rescued bro and plays his `BroIntroRoot` cutscene on first rescue — per-bro title/figure/bark from `cutscenes.assetbundle`, 1.0 s with letterbox; `SaveMe` is a separate blinking 23-frame bubble), 3 checkpoints (`CheckPoint` with a 33-frame flag that raises on activation and sets respawn; blocked by any living enemy within 64 px), `PureEvil` (Satan, 8 hits, thumbs-up animation), and 4 `Mook` enemies (patrol, alert reaction, shooting with original `mook2_anim`/`mook_gun_anim` sheets).
- **48 playable bro definitions + `BF_BRO=<id>` or `Tab` cycles live:** stats, body/gun sheets, HUD portraits and special-icon textures are loaded from [bro_defs.rs](src/assets/bro_defs.rs); HUD pips use `special_ammo`; move/jump/fire/duck/wall-climb constants come from the selected bro.
- **Playable Rambro (BroType 0):** original `RAMBO_anim` / `RAMBRO_gun_anim` / `Bullet Friendly` sheets, physics and firing constants from the prefab, running, ducking/crawling, jumping with original ballistics (coyote time + jump buffer), ladder climbing, knife wall-climbing (original `AnimateWallClimb`/`AnimateWallDrag` frames, hand alternation, stab cycle, and 190 px/s boost) / wall-jumping, per-bro primary projectiles extracted from each hero prefab (`projectile` reference: class, sprite sheet/anim frames, damage, life, collision size, wide/affect-scenery flags — e.g. Rambro `BulletRambro`, Brommando `Rocket`, Broracus `FlameBullet`, DemolitionBro bomb, BroDredd seeking bullet; TollBroad fires 6 scattered `FlameShotgunProjectile` pellets (damage 3/5, cone ±0.5 rad, one slower low pellet) plus the damage-5 main shot, and `FlameShotgunProjectile` can hit up to 6 targets per shot (BroMax/TollBroad); Xebro has no projectile and instead swings a transparent sword hitbox (`Xebro.SwingSwordEnemies`: 21x16 wide slash at +8/+6, damage 5, up to 8 targets, 0.09 s)), fired with the original 400 px/s + ±20 spread and swept collision; prefab `range` becomes an explosion on impact/expiry (Rocket 32 px / 10 dmg, SachelPack 28 / 25, DemolitionBroBomb 16 / 15, StickyGrenade 40 / 15, PlasmaBullet 6 / 2) BroDredd's `BulletSeeking` steers toward the nearest Mook/PureEvil within 80 px; SachelPack/DemolitionBroBomb/GrenadeStickyPrimary use prefab gravity (600 px/s²) + `bounceX/Y` + friction off walls/floor, SethBrondle's SlimeDrop falls with `gravityM` 1800; `maxPenetrations` is used by `BulletSnakeBroskin` (8 hits: Indiana/DirtyBrory/BroGummer/TrentBroser) and `BulletShockWave` (3: Bronan/Brolander) with a short per-hit cooldown so one enemy is not hit repeatedly while the projectile passes through, lives/death (enemy bullets kill in one hit unless invulnerable: the life is spent immediately and HUD shows the skull avatar / `LIVES N`, the body plays the original death frame (`AnimateDeath`, col 4 falling / col 5 grounded); after the 1.8 s `HeroController.broRespawnDelay` the next bro swaps in on the last checkpoint with 1 s invulnerability and his first-appearance cutscene, or when the last life is lost the black `MISSION FAILED` screen shows for 1.2 s and `RestartLevel` reloads the world with a fresh `LIVES 1` and the transport/countdown intro; `R` debug reset, `BF_KILL_AT=<sec>` debug death), special attack (`X`/`L`, gamepad East) with `SpecialAmmo` pips, original `AnimateSpecial` throw frames, and per-bro `specialGrenade` data/art extracted from the prefab (`SpecialDef`: class, sprite/anim, damage, range): standard `Grenade` (25/48), `GrenadeCluster` (splits into 3 short-fuse bomblets), `GrenadeSticky` (sticks on contact), `GrenadeMolotov` (detonates on first bounce + lingering fire ticks), `GrenadeTearGas` (lingering gas ticks), `GrenadeAirstrike` (blast + 3 falling rockets that explode for 25/48), `FlashBang` (white screen flash for 0.25 s + `FlashStun` pulse that stuns Mooks in radius for 3 s instead of damaging), `GrenadeHologram` (blast + temporary translucent decoy of the active bro that Mooks prefer as a target), Xebro's special is the extracted Chakram boomerang (`Chakram` prefab: 6 damage, 7-frame sprite, starts at 140 px/s and accelerates to 200, steers back to the player after 0.45 s and is caught; hits up to 6 targets); BroInBlack (no `specialGrenade` in the prefab) matches the original `UseSpecial` early return: no grenade spawned and ammo is not spent; gamepad support.

## Controls
| Action | Keyboard | Gamepad |
|---|---|---|
| Move / duck / ladder | `←/→/↑/↓` or `WASD` | Left Stick / D-Pad |
| Jump / wall-jump / wall-climb | `Space` / `↑` / `W` / `C` / `K` | South (`A` / `×`) |
| Fire | `Z` / `J` / LMB | West (`X` / `□`) / R2 |
| Special | `X` / `L` | East (`B` / `○`) |
| Knife melee | `V` / `F` / `U` / RMB | North (`Y` / `△`) / R1 |
| Cycle bro (debug) | `Tab` | — |
| Respawn at checkpoint | `R` | Select |

## Stack
- macOS / Apple Silicon (Metal)
- Rust: toolchain channel from `rust-toolchain.toml` (`1.100.0`), edition 2024
- Bevy `0.20.1` with features `2d`, `bevy_audio`, `wav` (`Cargo.toml`, `Cargo.lock`)
- Extractors: `uv run --with UnityPy --with Pillow python3 scripts/...`

## Commands
```bash
make extract-assets  # extract assets/local from /Applications/Broforce.app (gitignored)
make verify-level    # byte-for-byte verification of Level1a world against the original TextAsset
make compare         # capture the live original via MCP and pixel-compare against our Level1a frame
make check           # cargo fmt --check + clippy -D warnings + cargo test --locked
make build           # release build
make run             # build release and run ./target/release/broforce-rs
```

## `src/` Modules
- `src/main.rs` — Bevy App setup, camera (`DefaultHalfWidth = 227`), window maximization, `BF_SCREENSHOT` / `BF_CAM`.
- `src/input.rs` — unified keyboard, mouse, and gamepad input (`PlayerInput`).
- `src/level.rs` — parser for `assets/local/levels/level1a.full` (`RAWFG`, `RAWBG`, 121 doodads).
- `src/parallax.rs` — backdrop layers and exact `ParallaxFollow` math.
- `src/terrain.rs` — terrain grid, swept AABB collision, ladder/wall probes, rendering of all prefabs.
- `src/player.rs` — Rambro: physics, animations, ladders, wall-climb, shooting, camera follow.
- `src/doodads.rs` — gameplay doodads: cages, checkpoints/flags, PureEvil, and Mooks.
- `src/assets/` — `BRGA` loader and generated prefab tables (`level1_prefabs.rs`, `terrain_*.rs`).

## Frame Comparison with the Original
`make compare` reloads `Level1a` in the modded original via the `unity-inspector` MCP three times, keeps only pixels that are stable across those runs (removing rerolled scatter clouds, tile/doodad variants and the random hero), renders our frame with the same `BF_CAM` via `BF_SCREENSHOT`, and writes to `target/compare/`: `side_by_side.png`, `diff_raw.png`, `diff_structure.png`, `stable_mask.png`, and `diff_overlay.png`. The console prints divergence percentages over stable pixels and worst blocks with world coordinates. If the original did not pick Rambro, hero-dependent regions (portrait, grenade pips, player sprite, P1 bubble) are masked via `--hero-mask auto|on|off`; the structural diff (after blur) suppresses texture noise and highlights missing/extra objects and positional shifts.
