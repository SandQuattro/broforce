# Broforce-like · Roadmap

**December 22, 2026** · Project reset to a minimal starter kit; the game is being rewritten from scratch in Rust + Bevy `0.20.1` (macOS / Apple Silicon / Metal).

## Current State

- The `master` branch holds the working from-scratch rewrite foundation: exact `Level1a` parallax, full 1-to-1 terrain without placeholders, and playable Rambro with polished physics and controls (running, ducking, jumping, ladders, wall-slide/climb/jump, gamepad, `R` respawn).
- Local assets (`assets/local/`, gitignored) are rebuilt by four extractors via `make extract-assets`.

## Rewrite Progress

- [x] **`Level1a` backdrop (parallax).** Bevy skeleton, `BRGA` loader, `level1a.full` parser, window maximized to screen width. Sky (`sky`), scatter clouds (`parallaxClouds`), doodads 15–20/41, exact `ParallaxFollow` factors and formula from REA, layer ordering, camera start `(227, 168)` at `DefaultHalfWidth = 227`.
- [x] **First unit — Rambro.** Original `RAMBO_anim`/`RAMBRO_gun_anim`/`Bullet Friendly` sheets, frame-by-frame animation following `TestVanDammeAnim`, physics/firing constants, camera follow.
- [x] **`Level1a` terrain 1-to-1, no placeholders.** All block prefab arrays extracted (`extract_terrain_prefabs.py`); ported `DirtBlock.ShowForeground`, `BrickBlock.ShowForeground`, `BrickBlockBig`, 256-mask `ShowBrokenBackground`, `Map.WasBlockEarth`, `IsBlockSolidTerrain`, `IsTerrainCompatible`, `PsuedoRandomValue`, and barrel/ladder/door selection.
- [x] **`Level1a` gameplay doodads.** 2 cages, 3 checkpoints with raising flag, PureEvil (Satan), and 4 Mook shooters; bullets break cages, kill enemies, and clear the final checkpoint block.
- [x] **Controls, physics, and code polish.** Unified `src/input.rs` (keyboard, mouse, gamepad), swept AABB collisions without seam snags or tunneling, ladder climbing, knife wall-climbing (original frames, hand alternation, and `AnimateWallClimb` stab cycle) / wall-jumping, ducking and crawl-run, jump ballistics, animated bullets, `R` respawn and pit-fall protection, camera clamping along all 4 level bounds.
- [ ] Next step: tile/barrel destructibility, HUD, player lives/death, and expanded enemies (Mook variants, AI, damage).

## Already Reverse-Engineered (REA, `Assembly-CSharp.dll`)

MVID `9a5778c7-f9f9-4a92-bc05-b565fdc70cea`, `rea-agents 6.7.0`.

- **Raw map data.** Level sections store `TerrainType` byte-for-byte: `1 Earth`, `2 Stone`, `4 Bridge`, `6 Ladder`, `8 BigBlock`, `16 Barrel`, `18 Wood`, `21 CaveRock`, `43 CaveEarth`; background `7 BackgroundEarth`, `9 BackgroundStone`. Level 1's full `DoodadList` — 121 entries (including negative and out-of-bounds coordinates) — is stored in `assets/local/levels/level1a.full` alongside the `RAWFG`/`RAWBG` hex grids.
- **`MapData.GetGroundType`.** Earth and stone derive `GroundType` recursively from the cell above:
  - Earth: `EarthTop(0)` below empty space, `EarthMiddle(1)` below `EarthTop`, `Earth(2)` deeper;
  - Stone: `BrickTop(5)` / `BrickMiddle(6)` / `Brick(7)`;
  - other types map directly (`Bridge=12`, `Ladder=16`, `BigBlock=18`, `Barrel=26`, `Wood=33`, `CaveRock=42`, `CaveEarth=69`, `EarthBehind=3`, `BrickBehind=8`).
- **`DirtBlock.ShowForeground(true, false, false)`.** Piece sets are selected from `DirtBlock` prefab arrays: `topEdgesOpen`, `left/rightEdgesOpen`, `topDecorations`, `topDecorationsLarge`, `bottomDecorations`, `solidShallows`, `solidDeeps`, `solidDeepDecorations`. Conditions: absence of solid neighbors above/below/left/right, `PsuedoRandomValue(col,row,seed)` (thresholds `0.7` for top decorations, `0.6` for bottom, `0.93` for deep decorations, `0.5` for large), and `GroundType` compatibility.
- **`Map.PlaceDoodad`.** Variant is chosen from the theme's prefab array by `variation`; when `-1` or out of range, randomly. Level 1 uses `trees`, `treeBushes`, `treesBackground`, `treeBushesBackground`, `foliageBackground`, `parallax1..3`, `parallaxCloudDoodads`, `outdoorDoodads`, `indoorDoodads`, `crateDoodads`, `pureEvilDecor`, and `scaffoldingBackgroundDoodads`. All composites are extracted to `assets/local/env/l1/`.
- **Checkpoint flag.** `flagpole` 8×64 + 33 frames of `flag` (32 px stride, 26×32); rises 32 px at 130 px/s, frame advances every 0.027 s. Flag is hidden until activation.
- **Cage.** 2×2 prefab (`cage` 32×32 + captive `Hobro` + `SaveMe` bubble), anchor at `(col+1, row)`; composite and broken state live in `assets/local/env/l1/cage*.rgba`.
- **Bridge and ladders.** `BridgeWithGirders` (deck + support + railings) and `LadderBlock` (2 variants) are extracted from the original prefabs.

## From-Scratch Rewrite Plan

- [ ] **1. ECS & asset skeleton.** `BRGA` loader, `L1Sprites`/`level1_prefabs.rs`, audio, camera, app states.
- [ ] **2. `Level1a` loading.** `level1a.full` parser: ASCII grid for gameplay, `RAWFG`/`RAWBG`, all 121 doodads; spawn, checkpoints, cages, enemies, PureEvil, helicopter.
- [ ] **3. Platforming.** Running, jumping (coyote time + jump buffer), wall-slide/climb, ladders, tile collision.
- [ ] **4. Tile destruction & rendering.** HP/damage, explosions, chain-detonating barrels, collapses; dirt/bridge/ladder rendering per the rules above; finish brick/big blocks/caves.
- [ ] **5. Fighters.** At least 3 unique bros (primary attack, special with charges, knife); cage rescue: +1 life, bro swap, announcement.
- [ ] **6. Enemies & extraction.** Patrol → `!` → attack; reaction to floor destruction; helicopter with ladder and final explosion.
- [ ] **7. HUD, menus, input.** Keyboard/mouse/gamepad, win/lose screens, instant restart, profile.
- [ ] **8. Juice & audio.** Screen shake, hitstop, particles, recoil, original WAVs, music.
- [ ] **9. Verification.** Unit tests for core logic (tiles, explosions, barrels, collisions), `make check`, build and run on Metal.

## Still to Reverse-Engineer

- Brick/stone: `BrickBlock.ShowBrokenBackground` and `BlockBackgroundPrefabs` arrays (previously approximated with auto-tiling).
- `BrickBlockBig` (2×2), `CaveRock`/`CaveEarth`, `CrateBlock`/`BarrelBlock` — exact prefab composites.
- Remaining 5 maps (`Level1`, `Level2b`, `Level2`, `Level3b`, `LevelTrucks`) — their prefabs and doodads.
- Enemy, boss, and weapon prefabs (currently `assets/local` contains atlas slices rather than prefab composites).

## Verification

`make check` (`fmt` + `clippy -D warnings` + tests) must stay green at every step. Keep adding tests covering `level1a.full` loading, dirt/doodad piece selection, flag/cage behavior, and physics.
