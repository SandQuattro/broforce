# 1-to-1 Bro Parity Playbook (`src/player/bros/`)

Step-by-step workflow for bringing any remaining bro (`16..47`) to exact parity with `/Applications/Broforce.app` and `Assembly-CSharp.dll`.

## 1. Static & Prefab Audit

1. Read the decompiled C# class(es) in `assets/local/decompiled/` (regenerate once with `make decompile` if absent):
   - Primary weapon: `UseFire()`, `FireWeapon()`, `RunGun()`, `RunFiring()`, custom `Projectile` subclass (`Update`, `RunProjectile`, `HitUnits`, `MakeEffects`, `Death`).
   - Special ability: `UseSpecial()`, `PressSpecial()`, `ReleaseSpecial()`, custom `Grenade` / `Unit` / `Effect` subclasses.
   - Custom melee: check inheritance (`BroBase`, `PistolWhipBro`, `NorrisBro`, or overridden `StartCustomMelee` / `PerformMelee` / `meleeType`) and Fire-to-cancel / `ThrowBackGrenade` rules.
   - Passive / movement overrides: `ApplyFallingGravity`, `RunMovement`, `Damage`, `ReduceLives`, `SetGunSprite`.
2. Inspect serialized Unity prefab & material values via `uv run --with UnityPy`:
   - Verify serialized `damage`, `fireRate`, `fireDelay`, `specialAmmo`, `range`, `life`, `SpriteSM` `width/height/offset/pixelDimensions`, and any `Material` `_Color` / `_TintColor` overrides.
   - Check `assets/local/all/textures/` (from `make extract-all`) for any unextracted sprites or secondary sheets.
   - When static data is ambiguous, verify live in the modded original via `unity-inspector` MCP (`docs/unity-inspector-mcp.md`).

## 2. Asset Extraction

- Add missing textures to `scripts/extract_broforce_assets.py` (`wanted_direct` for `sharedtextures.assetbundle`, or `extract_extra_scene_vfx` for scene bundles).
- Re-run `uv run --with UnityPy --with pillow python3 scripts/extract_broforce_assets.py` and verify output `.rgba` files in `assets/local/`.
- Wire per-bro alternate textures into `PlayerSprites::load` (`alt_body`, `alt_gun`, `alt_special`) in `src/assets/mod.rs` or shared VFX into `VfxSprites` in `src/vfx.rs`.

## 3. Implementation (`src/player/bros/<bro>.rs`)

1. Create `src/player/bros/<bro>.rs` and register `pub mod <bro>;` in `src/player/bros/mod.rs`.
2. Add only the minimal state fields needed to `ActiveSpecialBuffs` in `src/player/mod.rs` and reset **every** field in `ActiveSpecialBuffs::clear_modes()`.
3. Wire hooks cleanly in:
   - `src/player/update.rs`: `fire_rate`, primary dispatch, `RunGun` overrides, custom melee start/tick/movement/body-frame/Fire-cancel, and gun/body sprite overrides.
   - `src/player/specials.rs`: `BroSpecialKind` dispatch, projectile/grenade stepping, or companion/effect updates.
   - `src/main.rs`: register any new dedicated `Update` system in the `.chain()` (keep systems `<= 16` params using `#[derive(SystemParam)]` if needed).

## 4. Tests & Live Verification

1. Add 2–3 focused headless e2e tests in `src/player/tests/bros.rs` covering primary ballistics/cadence, special mechanics, custom melee, and edge cases.
2. Run `cargo fmt && make check && make build && make verify-level`.
3. Capture and visually inspect live `./target/release/broforce-rs` screenshots (`BF_BRO=<id>` with `BF_AUTO_FIRE=1`, `BF_AUTO_SPECIAL=1`, `BF_KILL_AT`, `BF_SHOT_DELAY`) and verify zero warnings/errors/panics in stdout/stderr.
4. Update `ROADMAP.md` (check off the bro + update test count) and `README.md` (test count if changed), then commit and push cleanly without staging `assets/local/`.
