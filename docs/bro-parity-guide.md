# 1-to-1 Bro Parity Playbook (`src/player/bros/`)

Step-by-step workflow for bringing any remaining bro (`17..=47`) to exact parity with `/Applications/Broforce.app` and `Assembly-CSharp.dll`.

## 1. Static & Prefab Audit

1. Read the decompiled C# class(es) in `assets/local/decompiled/` (regenerate once with `make decompile` if absent):
   - Primary weapon: `UseFire()`, `FireWeapon()`, `RunGun()`, `RunFiring()`, custom `Projectile` subclass (`Update`, `RunProjectile`, `HitUnits`, `MakeEffects`, `Death`).
   - Special ability: `UseSpecial()`, `PressSpecial()`, `ReleaseSpecial()`, custom `Grenade` / `Unit` / `Effect` subclasses.
   - Custom melee: check inheritance (`BroBase`, `PistolWhipBro`, `NorrisBro`, or overridden `StartCustomMelee` / `PerformMelee` / `meleeType`) and Fire-to-cancel / `ThrowBackGrenade` rules.
   - Passive / movement overrides: `ApplyFallingGravity`, `RunMovement`, `Damage`, `ReduceLives`, `SetGunSprite`.
   - **Reachability gate:** a decompiled C# method counts only if the shipped game can actually reach it from live inputs, prefab wiring, or inheritance. Dead/unreachable methods must not be ported — for example, Dirty Brory (`DirtyHarry`) contains baseball-bat melee code in C#, but his shipped prefab/class wiring never reaches it.
2. Inspect serialized Unity prefab & material values via `uv run --with UnityPy`:
   - **The prefab value beats the C# default.** Whenever a C# field initializer disagrees with the serialized prefab (`damage`, `fireRate`, `fireDelay`, `specialAmmo`, `range`, `life`, `SpriteSM` `width/height/offset/pixelDimensions`, or `Material` `_Color` / `_TintColor`), trust the serialized prefab (and live runtime inspection if still ambiguous).
   - Check `assets/local/all/textures/` (from `make extract-all`) for any unextracted sprites or secondary sheets.
   - When static data is ambiguous, verify live in the modded original via `unity-inspector` MCP (`docs/unity-inspector-mcp.md`).

## 2. Asset Extraction

- Register extra per-bro sprite sheets in `EXTRA_SHEETS` in `scripts/extract_bro_defs.py` (which fails fast if a source texture is missing) and mirror the same paths in the exact same order in `extra_sheets(id)` in `src/assets/mod.rs` (`ExtraBase::Body` or `ExtraBase::Gun` fallback so indices never shift). Name each index `pub(crate) const EXTRA_<NAME>: usize` inside the bro module and index `PlayerSprites.extra`.
- Add shared VFX textures to `scripts/extract_broforce_assets.py` (`wanted_direct` for `sharedtextures.assetbundle`, or `extract_extra_scene_vfx` for scene bundles) and wire them into `VfxSprites` in `src/vfx.rs`.
- Re-run `uv run --with UnityPy --with Pillow python3 scripts/extract_bro_defs.py` (and `extract_broforce_assets.py` if shared VFX changed) and verify output `.rgba` files in `assets/local/`.

## 3. Implementation (`src/player/bros/<bro>.rs`)

1. Create `src/player/bros/<bro>.rs` and register `pub mod <bro>;` in `src/player/bros/mod.rs`.
2. Store all new per-bro runtime state in a dedicated nested state struct (`pub struct <Bro>State` with `Default`) mounted as a single field on `ActiveSpecialBuffs` in `src/player/mod.rs`, and reset it in `ActiveSpecialBuffs::clear_modes()` — do not add new flat fields to `ActiveSpecialBuffs`.
3. Wire per-bro behavior through the hooks in `src/player/bros/mod.rs` (`run_frame`, `input_locked`, `stat_scale`, `run_movement`, `run_primary`, `run_special`, `start_melee`, `tick_melee`, `body_look`, `gun_look`, `run_dead`, `intercept_death`) instead of adding ad-hoc `if def.id == ...` branches to `src/player/update.rs` or `update_player_life`:
   - `src/player/bros/mod.rs`: add a `match` arm for the bro in only the hooks it needs.
   - `src/player/specials.rs`: only if shared special/grenade behavior requires updates.
   - `src/main.rs`: register any dedicated entity `Update` system (using `BroEntityEnv`) in the `.chain()` (keep systems `<= 16` params using `#[derive(SystemParam)]`).

## 4. Tests & Live Verification

1. Add focused headless e2e tests in `src/player/tests/bros.rs` using the `bro_app(id)` / `run_for` / `spawn_mook` / `bullets` / `player_ammo` / `buffs` harness, driving behavior strictly through inputs (never writing bro state directly). Aim a test shot at the breast (7 px above the feet): the middle of the sprite of an enemy is his head, and a hit there is a head shot.
2. Run `cargo fmt && make check && make build && make verify-level`.
3. Capture and visually inspect live `./target/release/broforce-rs` screenshots (`BF_BRO=<id>` with `BF_SHOT_DELAY`, `BF_KILL_AT`, and the four capture hooks: `BF_AUTO_FIRE=1` held from frame 1, `BF_AUTO_FIRE=tap` repeating 0.25 s held / 0.35 s released from 1.5 s on, `BF_AUTO_SPECIAL=1` once at 1.05 s, and `BF_AUTO_MELEE=1` once at 1.05 s, at another time in seconds, as `=3.5`, or `hold` to keep the button down from then on) and verify zero warnings/errors/panics in stdout/stderr.
4. Update `ROADMAP.md` (check off the bro + update test count) and `README.md` (test count if changed), then commit and push cleanly without staging `assets/local/`.
