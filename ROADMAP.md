# Broforce-like · Roadmap

**December 24, 2026** · From-scratch rewrite of Broforce in Rust + Bevy `0.20.1` (macOS / Apple Silicon / Metal) with 1-to-1 Mission 1 (`Level1a`) parity and all 48 playable bros audited against `Assembly-CSharp.dll`.

## Completed Milestones (Mission 1 & Full 48-Bro Roster)

- [x] **1. ECS, asset extractors & `Level1a` backdrop (parallax).** `BRGA` loader, `level1a.full` parser (`RAWFG`/`RAWBG`, all 121 doodads), sky, scatter clouds, exact `ParallaxFollow` factors and formula, layer ordering, camera start `(227, 168)` at `DefaultHalfWidth = 227`, and `make verify-level` byte-for-byte verification.
- [x] **2. `Level1a` terrain 1-to-1, destructibility & physics.** Full prefab-driven rendering (`DirtBlock`, `BrickBlock`, 256-mask `ShowBrokenBackground`, `BrickBlockBig`, `CaveRock`/`CaveEarth`, `BridgeWithGirders`, ladders, doors, barrels), circular explosion carving, bullet/melee tile erosion & wall-graze chipping, passable dark collapsed backwalls, domino bridge collapse, delayed overhead ceiling crumble (`PendingBlockCollapse`), and physical crushing `FallingBlock` chunks that flatten Mooks/Cages below.
- [x] **3. Complete 48-bro roster audited against `Assembly-CSharp.dll` (`0..47`).** Every bro has extracted body/gun/HUD/projectile/special sprites plus authentic primary weapons, fire cadences, recoil, shell casings, smoke/plasma trails, and unique specials — including Bro in Black's `NoisyCricket` cyan sine beam + blue plasma blast + fullscreen `Quick Distortion Wobble` space-warp shader, Brominator & Bro Caesar spin-up miniguns with ramping recoil, Brobocop's hold-to-charge Auto-9 & neon-green `RobrocopTargetingSystem`, BroDredd's 360°-steerable `RemoteRocket`, Indiana's whip primary + `.44 Magnum` special, Ash's double-barrel reload & Chainsaw Rampage, Bronan's charged Great-Sword, Cherry's mid-air downward leg-gun hover, Brocketeer's jetpack hover, Brodator's charged spear, Dirty Brory's 6-shot `.44 Magnum` reload, Burt Brommer's `.50 cal` Elephant Gun, and Lee Broxmas's 12-knife directional fan.
- [x] **4. Enemies, gore, fire, swaying foliage & extraction.** Mook patrol/alert/shoot/panic/burning AI (`BurnOthers`), falling corpses (`RunDeadGravity`) that unground when floors break and gib into flying flesh chunks + blood drops on hard impact or blasts, lively Satan (`PureEvil`) finale boss fight, spreading `FirePatch` ground fires (oil barrels, Molotovs, flamethrower) that ignite Mooks and burn through wooden bridges, blast-swaying jungle palms/bushes (`TreeFoliage.Shake`/`Update`), cages with Hobro rescue + `BroIntroRoot` cutscenes, raising checkpoint flags, and full extraction helicopter finale (`AREA LIBERATED`).
- [x] **5. HUD, audio, juice & automated verification.** Reactive HUD portrait (firing/melee/scream/skull states), special ammo pips, `LIVES` counter, offscreen `+1` rescue indicator, `P1` spawn bubble, screen shake, hitstop, fullscreen WGSL shockwave distortion shader (`assets/shaders/distortion.wgsl`), 39 original WAV SFX clips + dynamic action/boss/victory music & heli loop, and 114 unit/e2e tests (`make check` + `make build` + `make verify-level`).

## Next Up

- [ ] **Campaign expansion (Missions 2–6).** Extract `Level1`, `Level2b`, `Level2`, `Level3b`, `LevelTrucks`, multi-level loader, mission transitions, and expanded enemy roster (Suicide Mook, Bruiser, Attack Dog, Big Guy, mines, boss helicopter).
- [ ] **Title menu, pause menu (`Esc`) & mission summary screen.** Authentic menu flow (`PLAY`, mission select, `EXIT`), pause overlay, and `AREA LIBERATED` stats screen with next-level progression.
- [ ] **Local 2-player co-op.** Shared dynamic camera zoom/framing, `P1`/`P2` keyboard + gamepad bindings, dual HUD portraits, and checkpoint respawn.

## Verification

`make check` (`cargo fmt --check` + `clippy -D warnings` + `cargo test --locked`), `make build`, `make verify-level`, and live offscreen visual checks of `./target/release/broforce-rs` stay green on every commit.
