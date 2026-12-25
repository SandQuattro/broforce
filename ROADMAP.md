# Broforce-like · Roadmap

**December 25, 2026** · From-scratch rewrite of Broforce in Rust + Bevy `0.20.1` (macOS / Apple Silicon / Metal) with 1-to-1 Mission 1 (`Level1a`) parity, modular per-bro architecture, and systematic 1-to-1 bro parity against `Assembly-CSharp.dll` and serialized Unity prefabs.

## Completed Milestones

- [x] **1. ECS, asset extractors & `Level1a` backdrop (parallax).** `BRGA` loader, `level1a.full` parser (`RAWFG`/`RAWBG`, all 121 doodads), sky, scatter clouds, exact `ParallaxFollow` factors and formula, layer ordering, camera start `(227, 168)` at `DefaultHalfWidth = 227`, and `make verify-level` byte-for-byte verification.
- [x] **2. `Level1a` terrain 1-to-1, destructibility & physics.** Full prefab-driven rendering (`DirtBlock`, `BrickBlock`, 256-mask `ShowBrokenBackground`, `BrickBlockBig`, `CaveRock`/`CaveEarth`, `BridgeWithGirders`, `Steel` checkpoint support blocks, ladders, doors, barrels), circular explosion carving, bullet/melee tile erosion & wall-graze chipping, passable dark collapsed backwalls, domino bridge collapse, delayed overhead ceiling crumble (`PendingBlockCollapse`), falling/crushing `Cage`s & `FallingBlock` chunks, decorative doodad collapse with original shrapnel/rock/wood/flesh atlas slicing.
- [x] **3. Complete 48-bro roster + modular `src/player/` architecture (`0..47`).** Extracted body/gun/HUD/projectile/special sprites for all 48 bros, refactored `src/player.rs` into `src/player/{mod,movement,weapons,specials,update,bros/*,tests/*}.rs` with dedicated per-bro modules, and verified all 48 slots with automated tests.
- [x] **4. Enemies, Satan (`PureEvil`) 1-to-1, gore, fire & extraction.** Mook patrol/alert/shoot/panic/burning AI (`BurnOthers`), falling corpses (`RunDeadGravity`) that gib into sliced `4×4` flesh chunks + blood drops, exact 1-to-1 unarmed laughing/fleeing/disintegrating `Satan` (`PureEvil` + `SatanAI` + `EvilSpunk`), spreading `FirePatch`, blast-swaying jungle palms/bushes (`TreeFoliage.Shake`/`Update`), cages with Hobro rescue + waving-flag `BroIntroRoot` cutscenes, raising checkpoint flags, and full extraction helicopter finale (`AREA LIBERATED`).
- [x] **5. HUD, audio, juice & automated verification.** Reactive HUD portrait, special ammo pips, `LIVES` counter, offscreen `+1` rescue indicator, `P1` spawn bubble, screen shake, hitstop, fullscreen WGSL shockwave distortion shader (`assets/shaders/distortion.wgsl`), 39 original WAV SFX clips + dynamic music, cleaned asset extractor (zero legacy prototype files), and 134 unit/e2e tests (`make check` + `make build` + `make verify-level`).
- [x] **6. Title menu, pause menu (`Esc`), cutscenes & mission summary.** Patriotic Main Menu (`BROFORCE` logo, waving US flag + scrolling `flagShadows`, mission & 48-bro selectors), Pause overlay, 1-to-1 `CLIP: rambro` 3.55 s waving-flag rescue cutscenes, `HeroTransport` sawtooth wipe + kinetic speed-lines, one-way truck/ladder platforms, variable hold-to-jump height, ladder-top hop, and `AREA LIBERATED` mission summary (`TIME | KILLS | BROS RESCUED`).
- [x] **7. Multi-level architecture, `TriggerManager` & `WM_Intro` Missions 1–4.** Full `Assembly-CSharp.dll` C# decompilation (`make decompile` -> 1,931 `.cs` files in gitignored `assets/local/decompiled/`), lossless binary `Campaign`/`MapData`/`TriggerInfo` extractor (`scripts/extract_campaigns.py`), zero `Level1a` hardcodes, `src/triggers.rs`, expanded terrain & enemies (`MookSuicide`, `MookBigGuy`, `MookParachute`, flying `PropaneRocket`), and mission progression across `Level1a`, `Level1`, `Level2b`, and `Level2`.

## 1-to-1 Bro Parity Progress (`src/player/bros/`)

Bringing each playable bro to exact C# + serialized Unity prefab parity (primary, special, custom melee, animations, textures, physics, and dedicated e2e tests):

- [x] **Indiana Brones (`id = 12`)** — `bros/indiana.rs`: 8-frame `64×64` whip windup (`+16 px` pixel-exact alignment), wall-clipped `indierope.png` crack (`damage = 5`, terrain `damage = 2`, panic, bullet deflection), 45-ray `TryAttachToBlock` overhead grapple + taut `Whip.png` pendulum swing with exact serialized `IndianaBrones.prefab` constants, and instant `.44 Magnum` (`BulletSnakeBroskin`, `800 px/s`, `damage = 15`, non-explosive piercing).
- [x] **Bro Dredd (`id = 7`)** — `bros/dredd.rs`: Lawgiver `BulletSeeking : DreddBullet` (`0.1× -> 320 px/s` acceleration, LOS heat-seeking `80 px` with `seekTurningSpeedM = 10.0`, `maxBounceCount = 2` wall ricochet), camera-following 4-way `RemoteRocket` (`120 px/s`, `6 s`, `damage = 30`, `range = 44`, `SetDoubleSpeed` 2× boost, Fire-to-detonate after `0.56 s`, `0.25 s` post-delay), and hold-to-taze stun baton melee (`row 8/9 cols 25..31`, sparks, shock-to-plasma escalation).
- [x] **Brade (`id = 6`)** — `bros/brade.rs`: 6-frame katana slash (`enemySwordDamage = 5`, serialized `groundSwordDamage = 2`, `+4 px` gun offset) + recharging energy-gated bullet deflection (`0.45 s` max), instant `0.50 s` invulnerable horizontal dash (`240 px/s`, `24 px` terrain carving, spinning blade cols `11..=18`, red-cape body cols `23..=24`, fading afterimages), and `ThrowingKnife` custom melee (`row 6 cols 25..=31`, follow-up chaining, `250 px/s`, `damage = 3`).
- [ ] **Remaining early & late roster (`0..47`)** — next candidates: `Brominator (10)` & `BroboCop (11)` final polish (already modularized in `bros/`), `Ash Brolliams (13)`, `Anderbro (14)`, `Boondock Bros (15)`, `Bro in Black (8)`, `Snake Broskin (9)`, `MacBrover (5)`, etc.

## Next Up

- [ ] **Campaign expansion (later biomes & bosses).** City / BurningJungle / Hell / Alien themes & parallax sets, `Helicopter` / `Portal` intro spawn modes, remaining enemies & hazards (Bruiser, Attack Dog, mines, boss helicopter / Terrorbot), and World Map campaign selector.
- [ ] **Local 2-player co-op.** Shared dynamic camera zoom/framing, `P1`/`P2` keyboard + gamepad bindings, dual HUD portraits, and checkpoint respawn.

## Verification

`make check` (`cargo fmt --check` + `clippy -D warnings` + `cargo test --locked`), `make build`, `make verify-level`, and live offscreen visual checks of `./target/release/broforce-rs` stay green on every commit.
