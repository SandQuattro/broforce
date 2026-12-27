# Lesson 3: Per-Bro Parity, Explosion Particle Density, and Bevy 0.20 ECS Patterns

Distilled from bringing the first **16 bros (`0..=15`)** to 1-to-1 original parity, upgrading explosion/terrain particle density, and fixing real runtime bugs caught by live screenshots and e2e tests.

## 1. Modular Per-Bro Architecture (`src/player/bros/`)

Splitting the monolithic `src/player.rs` into `src/player/{mod,movement,weapons,specials,update}.rs` plus dedicated `src/player/bros/<bro>.rs` modules kept 16 deep hero implementations isolated and regression-free:

- Put all C#-verified constants, custom components, firing helpers, melee state machines, and companion/special AI in `src/player/bros/<bro>.rs`.
- For bros `17..=47`, store per-bro state in a nested `<Bro>State` struct on `ActiveSpecialBuffs` (reset in `clear_modes()`), wire behavior through the central hooks in `src/player/bros/mod.rs` (`run_frame`, `input_locked`, `stat_scale`, `run_movement`, `run_primary`, `run_special`, `start_melee`, `tick_melee`, `body_look`, `gun_look`, `run_dead`, `intercept_death`), and declare extra sprite sheets via `EXTRA_SHEETS` (`scripts/extract_bro_defs.py`) + `extra_sheets(id)` (`src/assets/mod.rs`, `PlayerSprites.extra`) instead of growing flat fields or ad-hoc `update.rs` branches.
- Opening-roster bros (`0..=16`) continue to use `PlayerSprites` optional slots (`alt_body`, `alt_gun`, `alt_special`) and their existing `ActiveSpecialBuffs` fields, all reset inside `ActiveSpecialBuffs::clear_modes()` so swapping bros (`Tab` or cage rescue) never leaks state.

## 2. Check Both Decompiled C# *and* Unity Prefab/Material Properties

Decompiled C# tells you the logic, but Unity serialized prefabs and `Material` assets hold the actual visual truth:

- **The prefab value beats the C# default:** serialized Unity prefab fields override C# field initializers at runtime, so always verify `fireRate`, `fireDelay`, `damage`, `specialAmmo`, `range`, `life`, and `SpriteSM` dimensions in the prefab before coding.
- **A method counts only if the shipped game can reach it:** decompiled classes sometimes retain dead or bypassed methods. Verify live reachability before porting — for example, Dirty Brory (`DirtyHarry`) has baseball-bat melee code in C#, but the shipped prefab/inheritance path never reaches it.
- **Materials change colors completely:** `SnakeBroskin.hologramMaterial` (`SnakeBroSkinHologram`) has `_Color = (0, 1, 0, 1)` (pure luminous emerald green) paired with `Hologram BG.png` (`48×48`, 6-frame intro beam + 2-frame shimmering projector cone). Checking the prefab saved us from shipping a dark cyan silhouette.
- **Shader tints can exceed 1 (`Unlit/Depth Cutout With ColouredImage`):** the dust shader outputs `2 × vertex color × _TintColor × texture`, so the grey dust textures look almost white in the game. Read the shader and `_TintColor`, not only the texture. Dust also has prefab `z = 10` behind the blocks (`7..8`), so the ground covers its lower edge.
- **`SetLowerLeftPixel(x, y)` names the bottom edge of a cell:** `y = spritePixelHeight` is the top row of the sheet (row 0), and `spritePixelHeight * 2` is row 1. The old running frames of a prefab without `useNewFrames` (`MookRiotShield`) are in row 0, columns 0 to 3.
- **Panic (`Mook.Panic`, `blindTime`, `burnTime`):** search the callers before you add a reaction. Nothing calls `Panic` when a unit loses the ground, so a falling enemy only falls. The frames depend on the class: `Mook` uses cols `21 + frame % 8` of row 0 at `0.044455 s`, while `ScoutMook`, `MookBigGuy`, `SkinnedMook`, `MookSuicide`, and `MookDog` override `AnimateRunning`. An ability never touches `MookExtra.panic` itself: it sends a `PanicPulse` (`emit_panic`), and `apply_panic_pulses` holds the rules (the size of the enemy counts, walls do not, an enemy in panic keeps its direction). Do not replace a panic by `FlashStun`: a stunned enemy stands still, a scared one runs.
- **Arms of the enemies (`gunSprite`, `SetGunSprite`):** the gun sprite is the arms, not a muzzle effect, so hide it only where the original calls `DeactivateGun`. Check `m_Enabled` of its renderer in the prefab: scouts, grenadiers, bombers, dogs, and aliens have it off, and their arms are in the body sheet. Rows: 0 shooting (`gunFrame` 3 to 0, 0.0334 s each) and standing, 1 running (the column of the body), 2 carried upright and 3 coming down (`MookTrooper` only). Take the cell size from `pixelDimensions` of the gun, because `ZMookBigGuy` uses 36 px and an offset of 4 px. Never tie another signal, such as the alert, to the visibility of a sprite.
- **The sheets of the bros differ in height:** those of the seven Expendabros (ids 41 to 47) have eight rows, the others 16. A row that one bro has may be missing for another, and a cell below the sheet draws nothing, so the hero vanishes. Check all 48 sheets before a shared animation uses a new row (`src/player/flex.rs`).
- **Search the levels before you port a block:** the code of the exploding alien earth is complete, but no level of the original sets its probability.
- **A frame may take no time:** the first update of a level has `dt = 0`, so a zero step finds no floor and `grounded` turns false for that frame. Never start a reaction from that change alone.
- **4×4 particle atlases (`GridSheet`):** `FleshBitSmall1/2`, `FleshBitMedium1`, `Boulder Large Gibs`, `DirtBitSmall/2`, and `PlumePuffAnim` are **4×4 sprite grids**, not single sprites or horizontal strips. Always slice one cell `(col * w, row * h)` or attach `GridSheet { cols: 4 }` for animated puffs.
- **Alternating dual-wield `RunGun` (`BroHard`, `SnakeBroskin`, `BoondockBro`):** back-hand shots set `gunFrame = 6` and decay `6 -> 5 -> 4 -> 0`, explicitly skipping `3` (`if gunFrame == 3 { gunFrame = 0; }`). Let each bro module own its `dual_muzzle_alt` toggle — never toggle it in both the generic firing loop and the bro module.
- **Read the shader before you copy a tint:** the materials of the heroes use `2 * vertexColor * _TintColor * texture` with `_TintColor = 0.5`, so `SpriteSM.color` alone decides the colour. `HeroFaderSprite` is white: a dash trail is a copy of the body at 25 %, and no bro has a coloured one.
- **The only argument of a sound helper may be the pitch:** `PlaySpecial2Sound(float pitch)` plays at a fixed volume of 0.5, while `PlaySpecialSound(float volume)` takes the volume. Read the signature before you copy a number.
- **An empty override is behaviour:** `SkinnedMook.UseFire` and `MookRiotShield.FireWeapon` have no body, so these enemies never shoot although the prefab has a projectile and a fire rate.
- **Custom melee combo chaining (`BroBase` / `NorrisBro` / `PistolWhipBro`):** set `m.cooldown = 0.0` when delegating to a bro's own frame-based melee state machine; a non-zero generic `MELEE_COOLDOWN` swallows early combo taps (`meleeFollowUp`).
- **Melee type comes from the prefab (`BroBase.meleeType`):** do not guess it or draw a shared placeholder row. The old generic slash used body row 10, which is blank on the sheets of MacBrover, Bro in Black, Indiana Brones and Anderbro, so they disappeared during melee. `every_bro_stays_visible_during_melee` guards against blank cells.
- **A class can overrule the flags of its prefab:** `canWallClimb` is off in the prefab of Bronan, and `BronanTheBrobarian.CalculateMovement` turns it on again in every frame. Before a flag of a prefab goes into `bro_defs.rs`, search the class for assignments to it, and let the extractor record the final value.
- **The cell of an animated puff comes from its prefab (`SpriteSM.pixelDimensions`):** the rings of Anderbro's zone are 80 px cells in a sheet of 2048x128. Cut into 128 px cells, they looked like circles that run about.
- **A shot that changes sides becomes a `Bullet`:** `return_zone.rs` turns whatever the zone catches into a `Bullet` of the hero with a `Returned` beside it. The flight, hits, and blasts of `update_bullets` then hold for it, and the enemy systems no longer see it.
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

### Boss cutscenes (`src/boss_cutscene.rs`)

- **Extract the scene, do not redraw it.** One generic player for node trees and curves covers all 13 cutscenes; a new one needs only its `CutsceneName` in `scripts/extract_boss_cutscenes.py`.
- **The clip never ends (`IntroCutsceneController`):** its speed falls from 1 to 0 in the last half second before `FadeoutFrame`. Scrolling flags, letterbox strips, and animated cells run on their own clock and go on.
- **3D titles (`Text3D`):** they are meshes on layer 11 in front of a perspective camera of their own. The extractor bakes each title for its final pose, and the game only moves and scales the picture. The second line of a subtitle is a child of the first line, so its stage is the nearest ancestor that is not a title.
- **A card can stay up for minutes.** Every timer that runs under it is a bug: check that a system returns early while `CutsceneState.active`, or give it `run_if(no_boss_card)`.
- **Fullscreen passes see the overlay, too:** a shockwave that is running when the card starts would stay frozen over its picture. `update_distortion_waves` therefore uploads no waves during a cutscene.
- **A fullscreen pass touches everything on its camera and below it.** The original draws the sky, the world, the effects, and the interface with cameras of their own, and each image effect belongs to one of them. So do we: `src/layers.rs` gives every picture to a camera by its `z`. A pass that belongs to one layer reads its cover from the alpha of the picture, which `forget_cover` sets to 0 before the layer is drawn (`src/grade.rs`).
- **Cells of one sheet:** a sprite `rect` that ends exactly on the border of a cell can show a line of the neighbour cell. Shrink it by a fraction of a pixel.
- **Image effects work on encoded colours (`src/glow.rs`):** the original renders in gamma space, so its bloom and vignette add, blur, and multiply sRGB values. Encode the picture first and decode it in the last pass; the same formulas on linear colours look much weaker or stronger.
- **A shader that only cuts by a mask needs no shader in the port (`BloodSeepage`):** the extractor draws the mask at 49 thresholds into one strip, and the game picks the picture by `_SliceAmount` (`stages` in `scripts/extract_terrain_prefabs.py`).
- **Transparency differs between the colour spaces, too:** the original blends in gamma space and Bevy in linear space, so a dark picture with the same alpha lets more of a bright background through. The extractor corrects the alpha of the dark sprays with `1 - (1 - a)^2.2`.
- **Check a shader with numbers, not by eye:** freeze the time, capture one frame with the effect and one without it, calculate the effect from the second frame with the original formulas, and compare. Only rounding differences should remain.

### Camera zoom (`src/triggers.rs`, `follow_camera`)

- **The zoom is the scale of the camera entity.** Its children (HUD, black bars, cards) keep their size on the screen without any extra code. Code that needs the visible part of the level must multiply `VIEW_HALF_WIDTH` by the camera's `scale.x`.
- **The fast-forward changes the relative speed of `Time<Virtual>`.** `BF_SHOT_DELAY` counts the same time, so a capture shows the same moment of the level at any speed. Compare the timestamps in the log to see the difference.

## 4. Bevy 0.20 ECS Traps & Clean Patterns

- **16-parameter system limit:** Bevy systems fail `.chain()` trait bounds with a huge error as soon as a system reaches 17 parameters. Group resources into a `#[derive(SystemParam)]` struct (e.g. `BoondockEnv<'w>`) or merge disjoint queries (`grid_waves` in `update_grenades`).
- **Run every system in a test, even one that only draws:** Bevy checks the queries of a system when it first runs. `draw_fields` asked for `&Transform` of the camera and `&mut Transform` of its parts without a `Without<FieldPart>`; no test ran it, and the game stopped at the start with B0001. A test app needs no pictures for this check.
- **A shared list belongs to nobody:** `update_intro` wrote the platforms of its truck over the whole `OneWayPlatforms` in every frame. The tests of the other platforms run without that system, so only the real game showed that nobody could stand on them. A system takes back what it has laid itself, with `OneWayPlatforms::lay`, and a new mechanic is watched once in the built game.
- **Death-interception ordering (`SwitchToLeadBro`, `SnakeBroskin.Damage`):** if a companion system runs *before* `update_player_life`, never wipe companions solely on `life.dead`. Check `life.dead && life.hit_applied` so `update_player_life` gets first crack at cancelling lethal damage and promoting the trailing brother or auto-teleporting to the hologram.
- **Render sets are ordered weakly:** `Core2dSystems` are chained with `chain_weak`, which orders two systems only if the scheduler sees a conflict between them. It does not see the texture swap in `ViewTarget::post_process_write`, so give a post-process pass its own `.after(Core2dSystems::MainPass)`.
- **`DynamicUniformIndex<C>` outlives its component:** after `C` is taken off a camera, the index stays in the render world and points beyond the buffer, and the pass draws a black picture or an old one. Ask for `With<C>` in the `ViewQuery` of the pass, too.
- **A mesh without vertices makes Bevy warn in every frame.** Hide the entity and leave its last mesh alone while there is nothing to draw (`src/rain.rs`).
- **A melee strike (`StrikeBox`) lives for one frame:** `update_bullets` takes it away, so a system that runs later never sees it. Whatever a strike can hurt is asked before that, after `resolve_doodad_hits`, and reports to `StrikeHits`; do not skip these systems during hit-stop, or the strike is lost.
- **Same-frame deferred despawns:** `commands.entity(e).try_despawn()` applies at the next sync point, so an iteration loop later in the *same* system will still see `e`. Track `promoted_this_frame` / `just_spawned_*` flags to avoid 1-frame state flicker.
- **Zero orphaned sub-sprites:** attach dependent visuals (`MookParachute`, `BoondockCompanionGun`, `SnakeHoloBg`) via Bevy parent-child (`add_child` / `with_children`) so despawning the parent automatically cleans up every child. Also guard `Mook` parachute fall-damage (`fall_start_y` reset on canopy release) so paratroopers never die on gentle landings.

## 5. Fast Live Verification With Offscreen Screenshots

`auto_screenshot` (`BF_SCREENSHOT`) saves the PNG after `BF_SHOT_DELAY` (combinable with `BF_BRO`, `BF_LEVEL`, `BF_CAM`, `BF_KILL_AT`, and the four capture hooks: `BF_AUTO_FIRE=1` held from frame 1, `BF_AUTO_FIRE=tap` repeating 0.25 s held / 0.35 s released from 1.5 s on, `BF_AUTO_SPECIAL=1` once at 1.05 s, and `BF_AUTO_MELEE=1` once at 1.05 s, or `hold` to keep the button down from then on) but keeps the Bevy app running. Launch `./target/release/broforce-rs` in the background, poll until `[ -s "$png" ]`, sleep `0.15 s`, then `kill $pid`, check stdout/stderr for `warn|error|panic|missing`, and visually inspect every rendered frame with `read_file`. `BF_CAM` and `BF_SPAWN_AT` take world pixels, not cells: the feet on the ground of row `r` in column `c` are at `c * 16, r * 16 - 8`.
