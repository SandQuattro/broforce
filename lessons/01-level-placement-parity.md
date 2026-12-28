# Lesson 1. Tile, Unit, and Doodad Placement: The "Match the Original" Rule

Date: December 23, 2026.
Context: recreating Broforce `Level1a` (Rust + Bevy) from `Assembly-CSharp.dll`,
prefabs, and `WM_Intro(mouse)`.

## Key Takeaway

Original level data is only half the truth. The other half is **prefab runtime
logic**: `OnSpawned`, `Start`, `Block` scripts, and `CalculateGroundHeight` can
reposition, ground-snap, hide, or swap sprites after instantiation. Bugs almost
always arise not in the map data itself, but at the seam:
"raw byte → prefab → runtime position → sprite anchor → collision → z".

## What I Learned from This Task

1. **Byte-for-byte map parity does not guarantee world parity.**
   `RAWFG`/`RAWBG` and all 121 doodads matched byte-for-byte, yet:
   - `Satan` floated 8 px above the roof because `Satan::Start` calls
     `CalculateGroundHeight()` and snaps `Y` onto the ground;
   - `Hobro` inside the cage floated between the bars because `Cage::OnSpawned`
     places `rescueBro` at `(cage.x + 8, cage.y - 8)` rather than at the
     authored local position in the prefab;
   - `PureEvil` and `Mook` share the same 32×32 `SpriteSM` even though they
     visually appear differently scaled — always check `pixelDimensions`,
     `offset`, and `scale`, never eyeball.
2. **The extractor must mirror runtime behavior, not just dump prefabs.**
   If the original moves a child object in `Awake`/`Start`/`OnSpawned`, that
   offset must be applied in the extractor when compositing the sprite (or in
   spawn code), otherwise a static composite lies. Never edit generated files
   by hand — update the script, regenerate, and run `cargo fmt`.
3. **Original positions represent feet/center/anchor, not the top-left corner.**
   Be explicit for every object:
   - `pos` = feet (`Player::spawn` = `col * 16, row * 16`, then gravity lands
     on `ground_top = row * 16 + 8`);
   - sprite center = `feet + SPRITE_OFFSET_Y` (15 px for 32×32 units);
   - `SpriteSM.offset` shifts the sprite center relative to its transform;
   - transparent padding inside a 32×32 frame is part of prefab bounds and can
     create a false impression of floating.
4. **A cell's position is its center `(col*16, row*16)`, not `(col*16 + 8, ...)`.**
   The top of a solid cell is `cell_center_y + 8`. When spawning on a surface,
   scan downward for the first solid cell and place feet on its top rather than
   on the doodad cell's center.
5. **Bevy's 2D sprite sorting is unstable when `z` values are equal.**
   `sort_unstable_by_key(z)`: as the visible entity set changes (camera
   movement), overlapping sprites with identical `z` can swap draw order,
   causing textures to flicker/replace each other. Every spawned sprite needs a
   unique `z` (a monotonic step smaller than the gap between layers), and layer
   gaps must be generous; the background must stay strictly below terrain or
   expanding `z` ranges will break layer ordering.
   In the original a larger `Unit.zOffset` is farther from the camera: enemies
   (0.08–0.13) are drawn behind heroes (±0.05), a held enemy (−1) in front.
   Take the depth of an object from its prefab (position plus `SpriteSM.offset.z`)
   and turn it into ours with `decor::layer(depth)` instead of choosing a new
   layer: cage −10, closed door −7, railing −2, units 0, grass 1.8, crates 4,
   wide crates 6, ground 6.8, flags 8–9, trucks 10.
6. **Bullet and contact collisions must use real visual bounds.**
   A point at the bullet center plus a narrow box causes "hit it, didn't break".
   Use the full composite bounds (including `Hobro`, `SaveMe`, etc.) with
   margin for the bullet radius; verify system ordering (`update_player` →
   `resolve_doodad_hits` → `update_bullets`) and deferred `Commands` with a
   real e2e test, not just direct bullet injection.
7. **Slice sprite sheets from prefab metadata, not guesses.**
   Frame size comes from `SpriteSM.pixelDimensions` (`32×32` for
   `Satan`/`Mook`), not dividing texture width by eye. Satan's frames come from
   `BROVIL_anim`, and animation rows come from IL (`AnimateIdle`,
   `AnimateSpecial`, etc.).
8. **Gameplay objects have distinct pre- and post-activation states.**
   The checkpoint flag is hidden before activation, then raises and animates; only
   the Satan next to the last checkpoint blocks it; a broken cage must
   change its sprite/state rather than keeping the intact image.
9. **Tests must exercise the full gameplay path.**
   A unit test for "bullet inside cage" is useless if it injects the bullet
   manually. Use a headless `App` on the real `Level1a`, real systems, real
   input (`ButtonInput<KeyCode>` with `Z` held and `clear_just_pressed`), and
   assert the end state. A test that manually sets `fire_just_pressed` may fail
   to fire if the flag is not reset just like `read_player_input` does.
10. **Game fields `x`/`y` are not always the visual position; check `Start` and layering.**
    `Cage.OnSpawned` writes `BroforceObject.x/y`, while `RescueBro.Start` →
    `GetGroundHeightGround` moves the `Transform`, and `SetXY` fields drive
    logic. Visually, Hobro stands on the cage floor (`root - 24`), not on the
    middle crossbar; the `CageBig` sprite must draw **over** Hobro
    (`SpriteSM.offset.z = -15`), otherwise the bars end up behind him.
    `SaveMe` is a separate 23-frame reaction bubble, not part of the static
    cage graphic.
11. **Texture UV cropping: `0..1` with tiny overshoot is not "the whole texture".**
    Unity mesh UVs can slightly exceed `1.0` by `0.001..0.003` due to
    fractional bounds (e.g., `1.003`). Do not fall back to the entire atlas
    (`128×128`) whenever `max > 1.001`: clamp UVs to `[0, 1]` and crop the
    actual sub-region. Otherwise `Dirt_Grass002/3/4` and brick edges pull in the
    whole `jungle_dirt`/`temple_bricks_Edges` sheet instead of a 16×16 tile.
12. **Do not pre-resample prefab source crops to mesh dimensions.**
    The original maps a texture (e.g. 16×9 or 16×16) onto an 8.5×16 or 16×16
    mesh quad and point-samples it at screen resolution. Pre-resampling the
    crop to `round(world bounds)` with nearest-neighbor loses detail and
    distorts non-uniform scale (left/right edges). For single sprites, keep the
    native crop and store world bounds in `PieceDef` (`offset_x/y`,
    `width/height` in world units, not image pixels). For multi-part prefabs
    (ladders, barrels), keep the 1× composite as before.
13. **Random variants in the original reroll on every level load.**
    `Dirt_Grass001/002/...`, `Dirt_00x`, and `Dirt_RIGHT00x` are picked via
    `UnityEngine.Random`; after `restart_level`, the selection changes. A
    byte-for-byte comparison of a single frame against the live original will
    always show variant diffs even with exact rules — verify the pools, rules,
    and prefabs rather than one specific random roll (unless reproducing the
    RNG seed).
14. **Mesh UV orientation matters more than crop dimensions.**
    In `Dirt_Border_LEFT/RIGHT`, the UV axes are **transposed**: U (16 px) runs
    along world Y (16 units), and V (9 px) runs along world X (8.5 units).
    Simply stretching a 16×9 crop onto an 8.5×16 quad produces smeared vertical
    stripes. Orient the crop according to the vertex-to-UV mapping (90°
    rotation and flips) before compositing so 1 texel = 1 world px and the edge
    matches the original.
15. **The bridge prefab uses runtime scripts, not one static composite.**
    `BridgeWithGirders.FirstFrame` selects the deck frame based on column
    parity and missing neighbors, and enables the right end railing when the
    right neighbor is not a bridge; `BridgeSupport` is enabled, and the deck
    and its collider are gone, when `Map` finds another bridge right above
    (`BridgeUnderPiece`); `OffsetSprite` picks a random frame out of 6 from `bridgepolerope`
    for railings; `HangingBit` is only for hanging underside pieces. A single
    baked composite introduces repeating "black hinges" and identical railings
    that do not exist in the original.
16. **The camera follows the hero's feet with no look-ahead.**
    `HeroController.GetGetFollowPosition` returns the hero transform position
    (feet) as-is; `SortOfFollow.LateUpdate` computes
    `followPosLerp = Lerp(followPosLerp, followPos, clamp(dt,0,0.0334)*10)`
    and clamps to `DefaultHalfWidth` / half screen height. There is no `+18` Y
    offset and no horizontal facing `lead` in the original. At runtime when the
    hero stands still, `camera.position == player.transform.position`.
17. **Jumping has no release velocity cut and no fall gravity multiplier.**
    `Jump` sets `yI = jumpForce` (Rambo 260, Blade 305) and `jumpTime =
    JUMP_TIME (0.123)`, while `ApplyNormalGravity` applies `yI -= 1100 * t`
    every frame with `maxFallSpeed = -400`. Releasing jump does not cut upward
    velocity (no variable jump height) and falling is not scaled by 1.15.
    Rambo's analytical jump apex is ≈ 30.7 px (≈ 28.6 px at 1/60 timestep).
18. **Scatter clouds and random-variation outdoor doodads reroll in the original.**
    `Map.SetupBlocksCoroutine` (`cloudScatterType == 2`) scatters 5×3
    `parallaxClouds` using `Random.value` with a time-based seed, so cloud
    positions change on every level load. Doodads with `variation = -1`
    (`Map.PlaceDoodad`) also use `Random.Range(0, len)`; for outdoor (`type
    11`) in the reference run these are `DoodadSkullonSpike1/2`, not flat
    skulls on the ground. A single static seed/hash produces permanently wrong
    clouds and a missing second skull-on-spike before the bridge.
19. **Always do visual verification via `make compare`.**
    Eyeballing cropped images easily misses a vanished truck or doodad.
    `scripts/compare_level1a.py` captures the original via MCP and our frame at
    the exact same `BF_CAM`, outputting side-by-side images and worst-diff
    blocks in world coordinates. To filter out random clouds/variants, inspect
    `diff_structure.png`.
20. **Visual verification is mandatory.**
    Offscreen captures (`BF_SCREENSHOT` + `BF_CAM`) catch issues tests miss: a
    floating Satan, a shifted Hobro, an overly narrow hitbox, or a swapped
    layer. Before claiming "everything matches", capture a frame and compare it
    against the prefab/original.
21. **Leave whole units, not fractions, between neighbouring `z` layers.**
    `spawn_terrain` adds `seq * 1e-4` to every sprite, so on real levels decor
    drifts forward by tenths of a unit or more. The intro truck sat only 0.1-0.2
    in front of bushes and palms and ended up behind them. Check new layers
    against every campaign level, not against the base constants.
22. **Compare sprites as data first, and pictures only afterwards.**
    Every renderer of the running original has a texture, a cell of it, and a
    place. A dump of those from both games finds each missing, shifted, or
    mirrored sprite of a level, which nobody sees on a picture. Leave out what
    is random: variants with `variation = -1`, clouds, and frames of loops.
    Enable all blocks before a capture: `Map` switches off those outside the
    camera.
23. **A block asks for its neighbours while the level is being built.**
    `Map.PlaceGround` goes column by column from the left, so the block to the
    right does not exist yet: a rule that asks for both sides, such as the one
    of the ladder tops, sees the left side only. Check such a rule against the
    names of the prefabs in the running original, not against the code alone.

24. **An event that calls a method does not prove that anything happens.**
    `BurnAction` sets `burnTime` and `burnDamage` of a block, but the component of
    an untouched block is disabled, so its `Update` never burns it. Before an
    effect is ported from the code, look for `enabled` and watch it once in the
    running original.

25. **The number of a block does not name its look.**
    `Map.PlaceGround` takes the prefab from the `ThemeHolder` of the level, so
    block 4 is a rope, a plank, or a steel bridge, and block 1 has another
    `DirtBlockForegroundPrefabs` in every theme. Extract the holder that the
    prefab points to with all of its lists, not a picture that looks like it, and
    follow `foregroundPrefabs`, `backgroundPrefabs`, and `surfacePrefabs`
    separately: a brick has all three.
26. **A look is chosen once.**
    `FirstFrame` picks the body of a block, its grass, and its stones by the
    neighbours at the start. Afterwards only `ShowTopEdge` and its three sisters
    run, when a neighbour goes. Whoever draws a block anew after a change has to
    ask the map of the start for everything but the edges.
27. **The name of a texture is not its identity.**
    The jungle and the desert both have a texture `long_grass`, and an extractor
    that writes one file for each name gave the City the green grass of the
    jungle. Key the sheets on the file of the assets and the path id that the
    material points to, and give the second texture of a name a file of its own.
28. **`DoodadType` is an index in a list of the theme.**
    `Map.PlaceDoodad` takes the same type and variation from the `ThemeHolder` of
    the level or from `sharedObjectsReference`, sometimes with an offset (the
    refugees count from 3), and some prefabs of a list of pictures are something
    else (`DoodadBloodPool` among the grass). Check for every level that uses the
    theme that each variation it asks for is there.
29. **What a prefab holds is not all to be seen.**
    `GibHolder.Awake` hides its children: a trash bag was drawn with the 33 pieces
    that fly out of it. Look for the scripts that hide or move children before
    drawing them as layers. A ray along `-transform.up` also follows the turn that
    `Start` gives to the thing, so a turned web hangs on the wall, not on the floor.
30. **Add new pictures to a shared sheet at its end.**
    `assets/local/` serves every checkout, and an older build has the old places of
    the pictures compiled in. A new one in the middle moves all that follow.
31. **Two functions can share a name and differ in their answer.**
    `Map.IsBlockSolidTerrain(collumn, row)` and the one that takes a ground type
    first have lists of their own: skulls and pipes are only in the second. The
    back walls ask the first and `ShowForeground` the second, so with one list for
    both every row of a hill of skulls got a bright top edge. Compare the
    parameters of the call before you reuse a ported function.
32. **Blocks of one class can choose their pieces in different ways.**
    `PipeBlock` of the city has `onlyCompatibleWithSelf`, so its pieces fit the pipes
    around it. The pipe of the aliens is a `PipeBlock` too, but without that flag, and
    its pieces fit the ground: a lying pipe is a wall that is open to the left and to
    the right. Read the serialized flags of each prefab, and look at the extracted
    pieces in one sheet: a turned or unpainted piece in a frame is a wrong choice.
33. **A picture can begin behind the right edge of its texture.**
    The textures of the caves repeat, and some prefabs have a `lowerLeftPixel.x` beyond
    the width: take it modulo the width, or the piece comes out empty. A prefab that is
    nothing but a `DoodadPiece` is the opposite trap: it has a picture, but its `Awake`
    switches it off, so the original shows nothing at all.

## Checklist Before Adding or Editing Any Level Object

- [ ] Data is sourced from ground truth (`WM_Intro(mouse)`, `Assets/`), not
      transcribed by hand; `make verify-level` passes.
- [ ] Prefab `Transform` properties checked: `localPosition`, `localScale`,
      `offset`, `pixelDimensions`, and child dimensions.
- [ ] Runtime overrides checked: `Start`/`Awake`/`OnSpawned`/`Update`
      (gravity, `CalculateGroundHeight`, position overrides, hiding, locks,
      sprite swaps).
- [ ] Entity position meaning is clear: cell center, feet, or sprite center;
      ground top is `row*16 + 8`.
- [ ] Unit/object stands on ground or floats intentionally; verified on an
      actual rendered frame, not only by numbers.
- [ ] Sprite sheet/frame matches `pixelDimensions`; animation rows and rates
      come from IL, not guesswork.
- [ ] Every sprite has a unique `z`; relative layer order (backdrop → backwall
      → terrain → bridges/decor → overlays → units → bullets) is preserved.
- [ ] Collisions/hits use full visual bounds (with margin), not a point or a
      single cell.
- [ ] Input and system ordering are verified in headless e2e tests using real
      systems and `ButtonInput`/`PlayerInput`.
- [ ] Offscreen frame captured (multiple `BF_CAM` viewpoints if needed) and
      position/scale/layering visually checked.
- [ ] If an extractor changed, assets and metadata were regenerated, `cargo
      fmt` was run, and the diff of generated files was inspected; never
      hand-edit generated files.
