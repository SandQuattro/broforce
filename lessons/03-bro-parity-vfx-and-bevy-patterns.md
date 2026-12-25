# Lesson 3: Per-Bro Parity, Explosion Particle Density, and Bevy 0.20 ECS Patterns

Distilled from bringing the first **16 bros (`0..=15`)** to 1-to-1 original parity, upgrading explosion/terrain particle density, and fixing real runtime bugs caught by live screenshots and e2e tests.

## 1. Modular Per-Bro Architecture (`src/player/bros/`)

Splitting the monolithic `src/player.rs` into `src/player/{mod,movement,weapons,specials,update}.rs` plus dedicated `src/player/bros/<bro>.rs` modules kept 16 deep hero implementations isolated and regression-free:

- Put all C#-verified constants, custom components, firing helpers, melee state machines, and companion/special AI in `src/player/bros/<bro>.rs`.
- Reuse `PlayerSprites` optional slots (`alt_body`, `alt_gun`, `alt_special`) for alternate forms, second brothers (`Boondock`: Murphy body + Billy Connolly gun), or extra special sprites (`Brodell`: `rocket_dredd`, `Indiana`: `Whip.png`) instead of adding global fields.
- Reset every new `ActiveSpecialBuffs` field inside `ActiveSpecialBuffs::clear_modes()` so swapping bros (`Tab` or cage rescue) never leaks state.

## 2. Check Both Decompiled C# *and* Unity Prefab/Material Properties

Decompiled C# tells you the logic, but Unity serialized prefabs and `Material` assets hold the actual visual truth:

- **Materials change colors completely:** `SnakeBroskin.hologramMaterial` (`SnakeBroSkinHologram`) has `_Color = (0, 1, 0, 1)` (pure luminous emerald green) paired with `Hologram BG.png` (`48×48`, 6-frame intro beam + 2-frame shimmering projector cone). Checking the prefab saved us from shipping a dark cyan silhouette.
- **4×4 particle atlases (`GridSheet`):** `FleshBitSmall1/2`, `FleshBitMedium1`, `Boulder Large Gibs`, `DirtBitSmall/2`, and `PlumePuffAnim` are **4×4 sprite grids**, not single sprites or horizontal strips. Always slice one cell `(col * w, row * h)` or attach `GridSheet { cols: 4 }` for animated puffs.
- **Alternating dual-wield `RunGun` (`BroHard`, `SnakeBroskin`, `BoondockBro`):** back-hand shots set `gunFrame = 6` and decay `6 -> 5 -> 4 -> 0`, explicitly skipping `3` (`if gunFrame == 3 { gunFrame = 0; }`). Let each bro module own its `dual_muzzle_alt` toggle — never toggle it in both the generic firing loop and the bro module.
- **Custom melee combo chaining (`BroBase` / `NorrisBro` / `PistolWhipBro`):** set `m.cooldown = 0.0` when delegating to a bro's own frame-based melee state machine; a non-zero generic `MELEE_COOLDOWN` swallows early combo taps (`meleeFollowUp`).
- **Off-screen projectile spawns:** `BrodellWalker`'s `RocketBombardment` spawns at `(beacon.x - 615, beacon.y + 715)` in the upper-left sky. World-bounds culling in `weapons.rs` must exempt left/top bounds for sky-entry ordnance.

## 3. Original Broforce Explosion & Tile-Crumble Particle Density

Original Broforce feels explosive because **every single destroyed or collapsing tile** emits its own dense burst on top of the central blast:

- `Block.EffectsDestroyed` (`Block.cs`): **25 dirt/stone particles per carved tile** (`DirtBitSmall`, `DirtBitSmall2` 4×4 clods + `DirtBitSmall3` 2×2 dust specks).
- `BridgeBlock.EffectsDestroyed` (`BridgeBlock.cs`): **24 wood splinters per tile** (`WoodShrpnell.png`).
- `Block.EffectsCollapse` / `BridgeBlock.EffectsCollapse`: **20 dirt particles** per crumbling ceiling tile and **20–24 wood splinters** per collapsing bridge plank.
- `BarrelBlock.Explode` / `EffectsController.CreateExplosion`: **45–70 hot yellow→orange→red sparks** (`SparkBitFire/2`, `CreateSparkShower`) plus **3 fast arcing `PlumeTrail` projectiles** (`CreatePlumes`) trailing 4×4 `PlumePuffAnim` fire-to-smoke clouds.
- **Pitfalls fixed in `src/vfx.rs`:**
  - Keep `MAX_DEBRIS` generous (`1200`, not `260`) so multi-tile craters and cascading bridge collapses never choke out particles.
  - Fade debris alpha via `sprite.color.set_alpha(fade)` — overwriting `sprite.color = Color::srgba(1.0, 1.0, 1.0, fade)` wipes custom RGB spark/ember tints on frame 1!

## 4. Bevy 0.20 ECS Traps & Clean Patterns

- **16-parameter system limit:** Bevy systems fail `.chain()` trait bounds with a huge error as soon as a system reaches 17 parameters. Group resources into a `#[derive(SystemParam)]` struct (e.g. `BoondockEnv<'w>`) or merge disjoint queries (`grid_waves` in `update_grenades`).
- **Death-interception ordering (`SwitchToLeadBro`, `SnakeBroskin.Damage`):** if a companion system runs *before* `update_player_life`, never wipe companions solely on `life.dead`. Check `life.dead && life.hit_applied` so `update_player_life` gets first crack at cancelling lethal damage and promoting the trailing brother or auto-teleporting to the hologram.
- **Same-frame deferred despawns:** `commands.entity(e).try_despawn()` applies at the next sync point, so an iteration loop later in the *same* system will still see `e`. Track `promoted_this_frame` / `just_spawned_*` flags to avoid 1-frame state flicker.
- **Zero orphaned sub-sprites:** attach dependent visuals (`MookParachute`, `BoondockCompanionGun`, `SnakeHoloBg`) via Bevy parent-child (`add_child` / `with_children`) so despawning the parent automatically cleans up every child. Also guard `Mook` parachute fall-damage (`fall_start_y` reset on canopy release) so paratroopers never die on gentle landings.

## 5. Fast Live Verification With Offscreen Screenshots

`auto_screenshot` (`BF_SCREENSHOT`) saves the PNG after `BF_SHOT_DELAY` (combinable with `BF_BRO`, `BF_LEVEL`, `BF_CAM`, `BF_AUTO_FIRE`, `BF_AUTO_SPECIAL`, `BF_KILL_AT`) but keeps the Bevy app running. Launch `./target/release/broforce-rs` in the background, poll until `[ -s "$png" ]`, sleep `0.15 s`, then `kill $pid`, check stdout/stderr for `warn|error|panic|missing`, and visually inspect every rendered frame with `read_file`.
