# Lesson 2: Physics, Destruction, Prefab Gibs, and Multi-Level Campaign Parity

Key findings verified directly against decompiled `Assembly-CSharp.dll` (`make decompile` -> gitignored `assets/local/decompiled/`) and live runtime captures.

## 1. Decompile Once, Inspect Directly

- Instead of re-running ad-hoc CIL disassemblers, run `make decompile` (`ilspycmd` via Homebrew .NET with `DOTNET_ROOT="$(brew --prefix dotnet)/libexec" DOTNET_ROLL_FORWARD=Major`) to dump all 1,931 `.cs` files into `assets/local/decompiled/`.
- Always check the actual C# class (`TestVanDammeAnim.cs`, `HeroTransport.cs`, `CheckPoint.cs`, `Cage.cs`, `Block.cs`, `Map.cs`, `Doodad.cs`, `TriggerManager.cs`) before tuning constants or guessing edge-case behavior.

## 2. Prefab Extraction Pitfall: `DoodadPiece` Hidden Gibs & Odd-Width Rounding

- Many Unity doodad prefabs (e.g. `DoodadSkullonSpike1`, `DoodadSkullonSpike2`) embed **inactive `DoodadPiece` gib children** (`m_IsActive == 0`) rotated 90° that are only enabled when the prop shatters (`Doodad.DropGibs`).
- Never composite inactive child `GameObject`s or `DoodadPiece` components into static prefab sprites — filter on active hierarchy (`m_IsActive != 0`) and skip `DoodadPiece` in `scripts/extract_level1_prefabs.py`.
- For odd-width `SpriteSM` pieces, avoid truncating half-widths before offsetting; preserve exact world bounds so sprites sit flush on cell centers.

## 3. Movement Parity: Variable Jump Height, Ladders, and One-Way Platforms

- **Hold-to-jump (`TestVanDammeAnim.RunJumping`):** jump height is NOT a single impulse. Tap-jumping reaches `~30.7 px`, while holding Jump maintains upward `jumpTime` boost up to **`~58 px`** (clearing 3-tile ledges cleanly).
- **Ladder-top exit (`TestVanDammeAnim.ClimbLadder`):** exiting the top of a ladder applies a `0.07 s` upward hop so the hero steps smoothly onto the ledge, and ladder tops act as **one-way platforms** (`layer 15: Platform`) so bros stand on top of ladders without falling back down unless holding Down.
- **Ladder pose (`TestVanDammeAnim.AnimateClimbingLadder`):** `useNewLadderClimbingFrames` is `0` on every shipped hero prefab, so climbing uses row 0 (`frame % 4`, `0.044455 s`) with the gun visible. The row 5 ladder frames are never shown, and they are blank on some sheets (Dirty Brory, Tank Bro, Cherry, Brolander, part of Bro Lee), which made those bros invisible.
- **Shooting on ladders (`TestVanDammeAnim.RunFiring`):** firing has no `ClimbingLadder` check, so every bro attacks while climbing. Directional combo attacks (`BrocSnipes`, `TheBrode`, `BroLee`) and Cherry's downward shots switch to `Jumping`, and the combo bros cannot grab a ladder again until the attack ends (`IsOverLadder`).
- **Specials and melee on ladders (`TestVanDammeAnim.PressSpecial`, `BroBase.StartMelee`):** neither has a `ClimbingLadder` check. The hero stays on the ladder unless the attack itself sets `actionState = Jumping` (dashes, dives, somersaults, smashes, the end of Brochete's and Lee Broxmas's knife sprays). Input that a melee takes away on the ground still climbs the ladder (`bros::climbs_while_locked`).
- **Specials and melee on a wall (`BroBase.HitLeftWall`, `TestVanDammeAnim.ConstrainToWalls`):** there is no `WallDrag` check either; only `Xebro` and `IndianaBrones.StartKnifeMelee` have one. `AnimateWallClimb` does not run during an attack, so the climb pauses, and held Up or Jump keeps `ClampWallDragYI` at `0`, so the hero does not slip. A melee that has already hit ends against the wall. Because the climb waits for `using_special`, a special that never clears that flag also ends climbing for good: `every_special_ends` checks all bros.
- **Shooting from a wall (`TestVanDammeAnim.RunFiring`):** there is no `WallDrag` check here either. The gun sprite stays hidden and most `RunGun` methods stop their countdown on the wall (those of `Brochete`, `LeeBroxmas`, `Broffy`, `BroveHeart` and `BroGummer` do not). Only `Xebro` lets go of the wall for his sword, and he cannot grip it again until the swing ends. `IndianaBrones` gets `xIBlast` away from the wall, a separate speed that fades on its own: an acceleration step wipes the same push if it goes into `vel.x`.
- **Wall grip (`ConstrainToWalls`, `ClampWallDragYI`):** the hero takes a grip only when he rises slower than `maxWallClimbYI` (`100 px/s`) or already climbs, and only more than `6 px` above the ground. `wallDragTime` (`0.2 s`, `0.25 s` after a shot) then keeps him in place; the slide starts after it. Until the grip, `AnimateWallAnticipation` shows the first two climbing frames.
- **Grenades thrown next to a wall (`Grenade.Launch`):** a hand is closer to the wall of a ladder shaft than the grenade radius, so the grenade starts inside the wall. `Launch` moves it out and scales its speed by `-0.6`; without that step it hangs in the wall. `SachelPackTurkey` is a `Projectile`, so it sticks to the wall instead (`CheckSpawnPoint`).
- **Somersault round a ceiling edge (`TestVanDammeAnim.ConstrainToCeiling`):** a rising bro with Up or Jump held, whose trailing side is under a ceiling and whose leading side is free, flips round the edge at `100 px/s`. While Jump is held, `jumpTime` keeps every step at the full `jumpForce`, which lifts the bro over the block. Take the vertical step of the frame before the ceiling check changes the speed; a flip that uses the corrected speed never clears the edge.
- **Sprint (`StartDashing`, `CheckDashing`, `BroBase.Update`):** `dashing` is a state, not a speed. Bros that test it (`BronanTheBrobarian`, `CherryBroling`, `TheBrocketeer`, `TankBro`, `Desperabro`) must read `Sprint::active`, never guess it from `vel.x`. A dash asked for in the air only sets `delayedDashing`; the next landing with a held direction starts it. The original ends a dash on the release of Right in any state, but on the release of Left only on the ground. Bros that steer something else (`bros::input_locked`) freeze the sprint, so taps for a car or a tank raise no dust.
- **Ceiling hang (`HitCeiling`, `RunHanging`):** a prefab flag does not prove that a mechanic is reachable. `canCeilingHang` is set on every bro, but the check behind it looks for the `Hanging` layer, which only the vine doodad carries, and none of the 25 levels has that doodad. Search the level data for the trigger of a mechanic before you port it. `BrondleFly` overrides the check with any ground, so his hang is the one to port.
- **Landing roll (`TestVanDammeAnim.RollOnLand`):** a landing faster than `350 px/s` with a held direction plays 13 cells of row 1 from col 19 at the running rate, if the prefab has `doRollOnLand`. Fire and melee cancel it.
- **Remote-controlled specials (`TestVanDammeAnim.CheckInput`, `Brobocop.CheckInput`):** while a special is steered, directions *and* jump are taken away from the hero, not just walking. Mask the local `input` once at the top of `update_player` (Up also sets `jump_*` and `move_y`); the special reads `PlayerInput` itself. For `0.25 s` after Bro Dredd's rocket (`controllingProjectileDelay`) only the jump button works.
- **Explosive blocks (`BarrelBlock.DamageInternal`):** a hit only lights the fuse (`delayExplosionTime`: propane `1.0 s`); the block stays in place until it launches or explodes. Never clear the cell in the damage helper: `damage_terrain_cell` lights `TerrainGrid::lit_barrels` and `update_lit_barrels` sets the block off. Propane also occupies the cell above its base. A tank that falls or is rolled burns the same fuse where it stops and then launches (`PropaneBlock.Land` / `FinishRoll`); only other barrels blow up on landing.
- **One-way `Platform` colliders (`HeroTransport`):** the intro truck prefab has three distinct `layer 15: Platform` `BoxCollider`s relative to `(truck.x, truck.y)` — canopy roof (`x in [-15, 35], top = +47`), cab roof (`x in [-40, -15], top = +44`), and rear tailgate (`x in [21.525, 47.075], top = +20.1`). Heroes jump upward through them, step smoothly across the 3 px cab-to-canopy step, land when descending, and drop through when holding Down. The truck itself also falls under `700 px/s²` gravity (`HeroTransport.RunFalling`) if terrain under its 5 ground probes (`-32, -16, 0, +16, +32`) is destroyed.

## 4. Preventing Floating Objects on Destructible Terrain

Original Broforce uses **three distinct mechanisms** depending on object type — never lump them together:

1. **Structural protection (`replaceOnCollapse = true; replacementBlockType = GroundType.Steel`):**
   - Used by `CheckPoint` (3 blocks directly beneath: `X-16, X, X+16`), `SuperCheckpoint` (2 blocks), `ZiplinePoint`, `Switch`, `TeleportDoor`, Perk Shop terminals, and `LevelEventActionType.CollapseToSteel`.
   - When any protected ground tile collapses (from explosions, bullets, melee, fire, bridge crumble, or overhead crumble), `Block.DestroyBlockInternal` replaces it with indestructible riveted **`Steel`** (`Steel.png`, `raw = 13`) instead of air. Flags never float and players always retain a respawn pad.
   - Because the tile stays solid (`13`), neither `DelayedCollapseAbove` nor `CrumbleBridge` should treat it as an empty hole.
2. **Physical falling & crushing (`Cage.cs` + `FallingBlock`):**
   - A 2×2 `Cage` rests on two ground columns (`center.x - 8` and `center.x + 8`, bottom `center.y - 16`). When **both** supporting columns become empty, `Cage.StartFalling()` accelerates downward at **`1000 px/s²`** (terminal `-1200 px/s`), carries the caged `RescueBro` and `SaveMe!` bubble inside, crushes enemies underneath, and **shatters open on ground impact** (`DamageType.Crush`) with camera shake (`0.22`) to free the Hobro.
   - Grounded Mook corpses (`RunDeadGravity`) also unground when the floor beneath them breaks and gib into flying flesh/blood particles on hard impact (`vel.y <= -350`) or nearby blasts.
3. **Terrain-attached decorative doodads (`Doodad.cs` + `DoodadScaffolding.cs`):**
   - Surface props (`trees`, `bushes`, `skull stakes`, `crates`, `indoor props`, `doors`) attach downward up to `48 px` (3 tiles); `DoodadScaffolding` attaches to ground below, side walls, or stacked scaffolding beneath it.
   - Losing all original supports — or taking a nearby explosion (for breakable props) — triggers `Doodad.Collapse()` permanently (recorded in `TerrainGrid.collapsed_doodads`) and emits wood/foliage debris gibs (`WoodDebris` / `FoliageDebris`) and `TileBreakWood` SFX.

## 5. Binary `Campaign` / `MapData` / `TriggerInfo` Extraction

- Campaign `TextAsset`s (`WM_*` in `StreamingAssets`) are raw binary starting with `uint32 0x907E824A` (`2424244810`) followed by `Campaign.Deserialize`.
- **Never** read them from UTF-8-decoded dumps (`assets/local/all/text/`), which corrupt high bytes (`> 0x7F`). Always read raw bytes directly through `UnityPy` via `.encode("utf-8", "surrogateescape")` (as in `scripts/extract_campaigns.py`).
- Never hardcode `Level1a` geometry: truck/hero start comes from `Map.FindStartLocation` (scan `col = 0` top-down for first solid tile after air, `x = 80`), and the final checkpoint that summons the extraction chopper is the checkpoint **closest to `PureEvil` (Satan)** — not the rightmost `x`, which breaks on vertical levels (`Level2b`, `Level2`).

## 6. Bevy 0.20 Pitfalls Caught Along the Way

- **B0001 query conflicts:** any system holding multiple queries over `Transform` (e.g. `update_falling_cages` mutating `Cage`, `Rescue`, and `SaveMeBubble` transforms while reading `Mook`/`PureEvil` transforms) MUST pair every query with mutually disjoint `With`/`Without` filters.
- **Offscreen capture verification:** always verify gameplay & visual changes against `./target/release/broforce-rs` (`BF_SCREENSHOT`, `BF_CAM`, `BF_SPAWN_AT`, `BF_BLAST`, `BF_LEVEL`), not unit tests alone.
