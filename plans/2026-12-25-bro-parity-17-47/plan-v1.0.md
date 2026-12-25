# Fullsend: 1-to-1 Bro Parity (17..=47) Implementation Plan v1.0

**Date:** 2026-12-25
**Status:** in-progress
**Spec:** ./spec.md
**Goal:** Replace every placeholder for bros 17..=47 with a dedicated module that matches the shipped original in primary, special, melee, passives and sprites.
**Architecture:** Each bro owns one file in `src/player/bros/` and one nested state in `ActiveSpecialBuffs`. `update_player` reaches the modules through a small set of `match`-by-id hooks in `src/player/bros/mod.rs`. Entities that outlive the player's frame run in one new `.chain()` group in `src/main.rs`, and each of those systems takes `BroEntityEnv`.
**Tech Stack:** Rust 2024, Bevy 0.20.1, Python 3 + UnityPy + Pillow

> For agentic workers: implement task-by-task. Checkbox syntax for tracking.

## File Map

### Modify

| Path | Tasks | Change |
| --- | --- | --- |
| `scripts/extract_broforce_assets.py` | T1.1, T3.1, T4.2, T5.2, T6.4 | Restore `BRO_SHEETS`. Add shared effect textures. |
| `scripts/extract_bro_defs.py` | T1.1 and every task that changes a data row or an extra sheet | Add `EXTRA_SHEETS`. Correct `CUSTOM_SPECIAL_REFS`. |
| `src/assets/bro_defs.rs` | every bro task that changes a row | Regenerated only. |
| `src/assets/mod.rs` | T1.1, T1.4, T2.2, T3.4, T4.2, T5.1, T5.2, T5.3, T6.2, T6.3, T7.3, T8.1, T8.2, T8.3 | `PlayerSprites.extra`, `extra_sheets(id)`, corrected prefab assertions. |
| `src/player/bros/mod.rs` | all | Module list, `BroCtx`, hooks, strike helpers, `BroShotQuery`, `BroEntityEnv`. |
| `src/player/bros/{rambro,brodell,brohard,brominator,brobocop,macbrover,brochete}.rs` | T2.1, T4.3, T5.1, T5.4, T6.1, T6.2, T6.3, T7.4, T8.2 | Visibility or id gate only. No behaviour change for ids 0..=16. |
| `src/player/mod.rs` | all | One nested state per bro, `clear_modes()`, ammo start, death hook. |
| `src/player/update.rs` | all | Call hooks. Delete placeholder branches. |
| `src/player/specials.rs` | all | Delete ported arms. Extend `GrenadeCluster`. |
| `src/player/weapons.rs` | T1.2, T1.6, T3.2, T3.3, T5.1, T5.2, T5.3, T6.2, T6.3, T7.3, T8.2, T8.3, T8.4 | `StrikeBox`, `StrikeHits`, `ShotEnv`, new shot steps. |
| `src/main.rs` | T1.1 to T8.3 | New bro-entity system group. |
| `src/player/movement.rs` | T7.3 | Ceiling hang for Seth Brondle. |
| `src/input.rs` | T1.1, T1.5 | Two capture hooks, `special_held`. |
| `src/doodads.rs` | T1.1, T1.2, T2.4, T3.4, T4.2, T6.3, T8.1, T8.3 | Strike hits, player visibility, dance, revive as ally, hits on the tank. |
| `src/vfx.rs`, `src/audio.rs` | T1.2 and bro tasks (C10) | Only effects and sounds that a ported bro emits. |
| `src/intro.rs` | T1.1 | `extra` in one `PlayerSprites` literal. |
| `src/player/tests/mod.rs`, `src/player/tests/bros.rs` | all | Test helpers, new tests, corrected placeholder assertions. |
| `README.md`, `ROADMAP.md` | T1.G to T8.G | Test count and roster status. |
| `docs/bro-parity-guide.md`, `lessons/03-bro-parity-vfx-and-bevy-patterns.md` | T1.1 | Prefab-over-C# rule, reachability rule, capture hooks. |

### Create

| Phase | Path |
| --- | --- |
| P1 | `src/player/bros/ground_wave.rs`, `src/player/bros/electric_zap.rs`, `src/player/bros/punch.rs`, `src/player/bros/bronan.rs`, `src/player/bros/broheart.rs`, `src/player/bros/brolander.rs`, `src/player/bros/xebro.rs` |
| P2 | `src/player/bros/broc_snipes.rs`, `src/player/bros/the_brode.rs`, `src/player/bros/bro_lee.rs`, `src/player/bros/broden.rs` |
| P3 | `src/player/bros/flame_wall.rs`, `src/player/bros/ripbro.rs`, `src/player/bros/toll_broad.rs`, `src/player/bros/bro_max.rs`, `src/player/bros/desperabro.rs` |
| P4 | `src/player/bros/van_damme_kick.rs`, `src/player/bros/time_bro.rs`, `src/player/bros/broniversal.rs`, `src/player/bros/trent_broser.rs`, `src/player/bros/dirty_brory.rs` |
| P5 | `src/player/bros/broddock.rs`, `src/player/bros/demolition_bro.rs`, `src/player/bros/bronnar_jensen.rs`, `src/player/bros/broney_ross.rs` |
| P6 | `src/player/bros/lee_broxmas.rs`, `src/player/bros/broffy.rs`, `src/player/bros/brodator.rs`, `src/player/bros/brofessional.rs` |
| P7 | `src/player/bros/cherry.rs`, `src/player/bros/brocketeer.rs`, `src/player/bros/seth_brondle.rs`, `src/player/bros/bro_caesar.rs` |
| P8 | `src/player/bros/double_bro_seven.rs`, `src/player/bros/burt_brommer.rs`, `src/player/bros/tank_bro.rs`, `src/player/bros/tank_bro_tank.rs` |

### Out of Scope

- Co-op, including boosts to other heroes (19, 20, 28 affect the local hero only).
- Campaigns, biomes, bosses and enemies that the current levels do not contain. This covers hell units for Broffy and melee-attacking Mooks for `BrocSnipes`' frontal block.
- Pilotable Mook mechs and `GrenadeAirstrike.callInMech`.
- Behaviour of ids 0..=16. Only visibility and id gates may change in their modules.
- Restructuring `update.rs`, `specials.rs` or `ActiveSpecialBuffs` beyond the lines that ported bros replace.
- Original code that the shipped game never runs: Dirty Brory's bat, Tank Bro's barrage, Bro Caesar's rocket and `CreateMinorGroundWave`, Brolander's `CreateMinorGroundWave` and inherited wave projectile, Lee Broxmas's six-frame spray, melee use of `disarmedGunMaterial` (C11), `ScaleProjectileWithPerks` values.
- `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `assets/local/` in commits.

## Tasks

### Contracts for all tasks

These names and rules are locked. A task may add to them only where it says so.

**C1. Units and sprite cells**

- `X, Y` in this plan means the hero's feet. `dir` is facing, `+1` or `-1`. Speeds are px/s. Forces are `(x, y)`.
- The repo transform is feet plus `SPRITE_OFFSET_Y` (15).
- Every sprite cell below is written `(col, row)` in repo coordinates for `frame_rect(col, row)`. The conversion is done: C# `SetLowerLeftPixel(c * w, n * h)` equals repo `(c, n - 1)`.
- `HitUnits` and `ExplodeUnits` ranges in C# are half extents. Pass them unchanged as `half`.
- `FL` is the C# `frame` counter. "hold +x" means that frame lasts `x` seconds longer than the normal step.

**C2. State**

- Each state is `#[derive(Debug, Clone, PartialEq, Default)] pub struct <Bro>State` in the bro's module. Write `Default` by hand when the cleared value is not zero.
- Add `pub <bro>: bros::<bro>::<Bro>State` to `ActiveSpecialBuffs` and `self.<bro> = Default::default();` to `clear_modes()`.
- Add the state to the test `clear_modes_resets_late_roster_state` (created in T1.3): set one field to a non-default value, call `clear_modes()`, compare with `Default`.
- Before you delete an old flat field, run `grep -rn "<field>" src` and move every reader. Fields read by ids 0..=16 stay.

**C3. Hooks in `src/player/bros/mod.rs`** (created in T1.1; each bro task adds its own `match` arms)

`BroCtx` bundles what `update_player` already owns: `commands: &mut Commands`, `player: &mut Player`, `def: &BroDef`, `sprites: &PlayerSprites`, `grid: &mut TerrainGrid`, `fb: &mut PlayerFeedback`, `input: &PlayerInput`, `life: Option<&mut PlayerLife>`, `rng: &mut u32`, `pos: Vec2` (feet, writable), `t: f32`.

| Hook | Result | Called |
| --- | --- | --- |
| `run_frame(ctx: &mut BroCtx)` | none | Each live frame, before input is applied. Passive timers and Fire-to-cancel. |
| `input_locked(id: usize, b: &ActiveSpecialBuffs) -> bool` | `true` replaces the hero's input with `PlayerInput::default()`. `ctx.input` keeps the real input. | Start of `update_player` |
| `stat_scale(id: usize, b: &ActiveSpecialBuffs) -> (f32, f32)` | Run-speed and jump-force multipliers, default `(1.0, 1.0)` | With `run_speed` and `jump_force` |
| `run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion` | `Motion { gravity: f32, max_fall: f32 }` multipliers, default `1.0` each. May write `player.vel`. | After horizontal input, before gravity |
| `run_primary(ctx: &mut BroCtx) -> bool` | `true` skips the generic firing block | Firing section |
| `run_special(ctx: &mut BroCtx) -> bool` | `true` skips `execute_special_release` | Special section. Replaces `brochete_handled_special`. |
| `start_melee(ctx: &mut BroCtx) -> bool` | `true` skips the generic slash and sets `m.cooldown = 0.0` | Melee press |
| `tick_melee(ctx: &mut BroCtx)` | none | After movement |
| `body_look(id: usize, b: &ActiveSpecialBuffs, player: &Player) -> Option<BodyLook>` | `BodyLook { sheet: Option<usize>, cell: (usize, usize) }`. `sheet` indexes `PlayerSprites.extra`. | Body frame chain, first |
| `gun_look(id: usize, b: &ActiveSpecialBuffs, player: &Player) -> Option<GunLook>` | `GunLook { sheet: Option<usize>, cell: (usize, usize), size: Vec2, offset: Vec2, hidden: bool }` | Gun sprite section, first |
| `run_dead(ctx: &mut BroCtx)` | none | In the `life.dead` early return of `update_player` |
| `intercept_death(id: usize, b: &mut ActiveSpecialBuffs, life: &mut PlayerLife, player: &mut Player, dt: f32) -> bool` | `true` means no life is lost in this frame | `update_player_life`, before `!hit_applied` |

**C4. Hits** (created in T1.2)

- `spawn_strike(commands, tag: &'static str, center: Vec2, half: Vec2, damage: i32, pierce: i32, force: Vec2) -> Entity` in `src/player/bros/mod.rs` spawns an invisible `Bullet` with `StrikeBox { half, force, tag }`. It hits once and never moves.
- `StrikeHits { pub hits: Vec<StrikeHit>, pub enemies: Vec<(Entity, Vec2)> }` is a resource. `StrikeHit { tag: &'static str, target: Entity, pos: Vec2, killed: bool, max_hp: i32 }`. `resolve_doodad_hits` appends to `hits` and refills `enemies` with the feet of all living Mooks each frame.
- `PlayerFeedback` gets the field `strikes: Option<ResMut<'w, StrikeHits>>`. The bro modules read it as `fb.strikes` in the next `update_player` and drain `hits` there. This adds no parameter to `update_player`.
- `strike_wall(commands, grid, fb, from: Vec2, to: Vec2, damage: i32) -> bool` damages the first solid cell on a ray.
- `damage_ground(commands, grid, fb, center: Vec2, radius: f32, damage: i32) -> bool` damages every solid cell whose box touches the circle. It ignites barrels.
- Bullet deflection uses the existing `deflect_timer`, `whip_deflect_center` and `whip_deflect_half`.

**C5. Extra sheets** (created in T1.1)

- `EXTRA_SHEETS: dict[int, list[tuple[str, str]]]` in `scripts/extract_bro_defs.py` maps an id to `(source texture, output path)` pairs. A missing texture stops the script with an error.
- `extra_sheets(id: usize) -> &'static [(&'static str, ExtraBase)]` in `src/assets/mod.rs` lists the same paths in the same order. `ExtraBase` is `Body` or `Gun`. A missing file loads the base sheet of that kind, so indices never shift.
- Each module names its indices as `pub(crate) const EXTRA_<NAME>: usize`.
- During a melee the original switches the gun object off (`BroBase.cs:857`). `gun_look` returns `hidden: true` for it. Only Broheart draws a disarmed gun sheet (C11).
- Add each output path to the `aux` list in `all_48_bros_have_authentic_specials_and_extracted_sprites` (`src/player/tests/bros.rs`).

**C6. Regeneration.** "Regenerate" in a task means these commands:

```bash
git show HEAD:src/assets/bro_defs.rs > /tmp/bro_defs_old.rs
uv run --with UnityPy --with Pillow python3 scripts/extract_bro_defs.py && cargo fmt
python3 -c "
import re
f=lambda p:{m.group(1):b for b in open(p).read().split('BroDef {')[1:] for m in [re.search(r'\bid: (\d+),',b)] if m}
a,b=f('/tmp/bro_defs_old.rs'),f('src/assets/bro_defs.rs')
print('changed ids:',[k for k in b if a.get(k)!=b[k]])"
git diff --stat -- src/assets/bro_intros.rs
```

Expected: `changed ids:` lists only the id that the task names, and the last command prints nothing. If another id appears, stop and find the cause. After a class name changes, run `grep -rn '"<OldClass>"' src` and update each reader.

**C7. Test harness** (created in T1.1, `src/player/tests/mod.rs`)

- `bro_app(id: usize) -> App`: `flat_test_app()` plus `ActiveBroDef`, `ActiveSpecialBuffs`, `TimeSlow`, `ScreenFlash`, `TerrainHealth`, all message types, `StrikeHits` (from T1.2 on), and the player, projectile, grenade and bro-entity systems in the same order as `src/main.rs`. Each phase adds its new systems here.
- `run_for(app: &mut App, seconds: f32, input: PlayerInput)`: steps at 1/60 s. `*_just_pressed` flags are true only in the first step.
- `spawn_mook(app: &mut App, feet: Vec2, hp: i32) -> Entity`.
- `bullets(app: &mut App) -> Vec<(Bullet, Vec2)>`: visible bullets only. Entities with `StrikeBox` are excluded.
- `player_ammo(app: &mut App) -> u8`, `buffs(app: &App) -> &ActiveSpecialBuffs`.
- The hero starts at feet `(48, 8)`, faces right, on a floor whose top is `y = 8`.
- Tests press inputs. They may place the hero, terrain and Mooks. They must not write bro state. The only exception is `clear_modes_resets_late_roster_state` (C2).
- Where the original uses `Random`, use the existing seeded generators. Tests assert ranges and counts, not exact samples.

**C8. Red, green and commit**

- "Expect red" means that `cargo test` exits non-zero because a locked name does not exist yet (`error[E0425]`, `E0432`, `E0433`, `E0609`) or because the new assertion fails. Any other failure is a mistake in the test.
- "Expect N passed" means the last line reads `test result: ok. N passed; 0 failed`.
- Before each commit run `cargo fmt && make check`. Expect exit code 0.
- Tests for ids 0..=16 pass without edits. Each corrected assertion cites the C# line or the prefab field in a comment.
- Commit with `git add src scripts docs lessons README.md ROADMAP.md && git commit -m "<message>"`. Never add `assets/local/`.
- The module header names each source (`File.cs:line` or prefab field) and lists unreachable original code.

**C9. Live capture.** Paste this function into the shell before a gate:

```bash
shot() { # shot <name> <delay-seconds> VAR=value...
  local png="/tmp/bro-parity/$1.png" log="/tmp/bro-parity/$1.log" delay="$2" pid; shift 2
  mkdir -p /tmp/bro-parity; rm -f "$png"
  env "$@" BF_SCREENSHOT="$png" BF_SHOT_DELAY="$delay" ./target/release/broforce-rs >"$log" 2>&1 &
  pid=$!
  for _ in $(seq 1 60); do [ -s "$png" ] && break; sleep 1; done
  sleep 1; kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null
  [ -s "$png" ] && echo "OK $png" || { echo "NO PNG $1"; return 1; }
  grep -niE 'panic|error|missing|warn' "$log" || true
}
```

Open each PNG and check four things: correct sheet, correct row, sprite not clipped, no z-fighting. Any log line that is not in `/tmp/bro-parity/baseline.log` is a failure.

| Hook | Effect |
| --- | --- |
| `BF_AUTO_FIRE=1` (exists) | Presses Fire in the first input frame and holds it. The opening wipe hides that first press, so it only shows weapons that repeat while held. |
| `BF_AUTO_FIRE=tap` (T1.1) | From 1.5 s on: 0.25 s held, 0.35 s released, repeated. For weapons that fire on press or on release. |
| `BF_AUTO_SPECIAL=1` (exists) | Presses Special once at 1.05 s. |
| `BF_AUTO_MELEE=1` (T1.1) | Presses Melee once at 1.05 s. |

If a frame misses the action, change the delay in steps of 0.05 s. If the static sources leave a visual question open, compare the frame with the original through `unity-inspector` (`docs/unity-inspector-mcp.md`). When the runtime disagrees, the runtime wins. Record the finding in `docs/` or `lessons/`.

**C10. Effects and sounds.** The cited C# methods also contain muzzle flashes, puffs, screen shake and sounds. Port each of them with the existing `VfxEvent` and `Sfx` variants. Add a variant only when no existing one matches. Take the shake value from the C# call. Do not add an effect that the original does not have.

**C11. Deviations from the spec.** These points were found in the decompiled sources and prefabs after the spec was approved. The spec's own rules decide them: the prefab wins over the C# default, and unreachable code is not ported.

| Spec text | Finding | Plan |
| --- | --- | --- |
| Extra sheet "Melee with a hidden gun: `disarmedGunMaterial`" | In a campaign only `BroveHeart.cs:90` reads this material. The other reader is the deathmatch reward phase (`TestVanDammeAnim.cs:1274-1276`). In a melee the gun object is off (`BroBase.cs:857`). | Extract it for 28 only. Hide the gun in every melee. |
| Extra sheet for 20, `Broniversal Soldier Gun Disarmed Anim` | Same reason. The spec names it explicitly. | Extract and load it, do not draw it. |
| Extra sheet for 39, `Viscera` | Only `Brochete.cs:447` reads `disembowelmentViscera`. | Extract and load it, do not draw it. |
| 31: sword with a shockwave on frame 4 | `TheBrolander.RunGun` (`:485-544`) overrides the only method that spawns `BulletShockWave`. | No projectile (T1.5). |
| 17: alternating uppercut | `punchCount` is never written. | One uppercut row (T1.3). |
| Tank rocket 80 px/s, shells 150/150 | The prefab `cannonFireSpeed` is 44. The shell code multiplies 150 by 0.9 (`TankBroTankTurret.cs:341-342`), which gives 135/135. | 44 and 135/135 (T8.3). |
| Delete `KatanaDash` and other arms after their last user | Brade (6) uses `KatanaDash`. Brommando (1) uses `DrunkRocketBarrage`. | Remove only the late ids (T2.4, T7.4, T8.3). |
| Replaced flat fields are deleted | Brobocop (11) reads `burst_left` and `burst_timer`. | They stay (T4.1, T4.2). |
| Known placeholder assertions | `bro_projectiles_match_original_prefabs` (`src/assets/mod.rs`) also asserts invented classes for 24, 36, 37, 38, 39 and a wrong gravity for 43. | Each bro task corrects its line. |

---

### T0.0 (`gate`): Baseline sanity check

**Files:** none in the repository.

- [ ] Create the branch in its own worktree. Skip this step if you are already on `feat/bro-parity-17-47`.
  ```bash
  git fetch origin
  git worktree add ../broforce-rs-parity -b feat/bro-parity-17-47 origin/master
  ln -s "$(pwd)/assets/local" ../broforce-rs-parity/assets/local
  cp -R plans ../broforce-rs-parity/ && cd ../broforce-rs-parity
  ```
- [ ] Run `git status --short` and `ls assets/local/special/0.rgba assets/local/decompiled/BroBase.cs`. Expect only `?? plans/` and both paths printed. If the C# file is missing, run `make decompile`.
- [ ] Run `make check && make build && make verify-level`. Expect exit code 0 and `test result: ok. 173 passed; 0 failed`.
- [ ] Paste `shot` from C9. Run `shot baseline 4 BF_BRO=0 BF_AUTO_FIRE=1`. Expect `OK /tmp/bro-parity/baseline.png`. Keep the log: later gates compare with it.
- [ ] If any command fails, stop. Do not start T1.1 on a red baseline.

---

### P1: Blades and shockwaves

### T1.1 (`heavy`): Generator repair, `PlayerSprites.extra`, hooks and `BroEntityEnv`

**Files**
- Modify: `scripts/extract_broforce_assets.py`, `scripts/extract_bro_defs.py`, `src/assets/mod.rs`, `src/doodads.rs` (literals at `:3452`, `:4351`), `src/intro.rs` (`:536`), `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/input.rs`, `src/main.rs`, `docs/bro-parity-guide.md`, `lessons/03-bro-parity-vfx-and-bevy-patterns.md`
- Test: `src/player/tests/mod.rs`, `src/player/tests/bros.rs`

**Interfaces**
- `PlayerSprites.extra: Vec<Handle<Image>>`, `extra_sheets(id)`, `ExtraBase` (C5).
- `BroCtx`, `Motion`, `BodyLook`, `GunLook` and the hooks (C3). Every hook starts with only a default arm, except `run_special`, whose arm `16` calls `brochete::tick_machete_spray`.
- `#[derive(SystemParam)] pub struct BroEntityEnv<'w> { pub active_bro: Option<Res<'w, ActiveBroDef>>, pub sprites: Option<Res<'w, PlayerSprites>>, pub vfx_sprites: Option<Res<'w, VfxSprites>>, pub input: Option<Res<'w, PlayerInput>>, pub fb: PlayerFeedback<'w> }` with `paused(&self) -> bool` (cutscene, mission fail or hitstop) and `owner_is(&self, id: usize) -> bool`.
- `src/main.rs` gets one new `.chain()` group between the group that ends with `update_enemy_bullets` and the group that starts with `debug_kill_player`. T1.2 puts the first two systems in it. Until then the group does not exist, because an empty tuple does not compile.

**Steps**
- [ ] Write the failing tests in `src/player/tests/bros.rs`:
  - `extra_sheets_fall_back_to_base_sheet`: `PlayerSprites::load` with an empty temporary root and an id that has extras returns `extra.len() == extra_sheets(id).len()`. Add a `#[cfg(test)]` table entry `usize::MAX` for this test, so that it does not depend on a later task.
  - `bro_hooks_leave_opening_roster_untouched`: for ids 0..=15, `run_special`, `run_primary` and `start_melee` return `false`, `stat_scale` returns `(1.0, 1.0)` and `body_look` returns `None`.
- [ ] Run `cargo test --locked extra_sheets_fall_back && cargo test --locked bro_hooks_leave`. Expect red.
- [ ] Confirm the generator defect: `uv run --with UnityPy --with Pillow python3 scripts/extract_bro_defs.py`. Expect `AttributeError` that names `BRO_SHEETS`.
- [ ] Copy the `BRO_SHEETS` block (48 rows) with its trailing `# <idx> <Name>` comments from `git show 0215985^:scripts/extract_broforce_assets.py`. `display_names()` parses those comments, so do not reformat them. Restore only this table, not the loop that used it.
- [ ] Prove the repair before any data change:
  ```bash
  uv run --with UnityPy --with Pillow python3 scripts/extract_bro_defs.py && cargo fmt
  git diff --exit-code src/assets/bro_defs.rs src/assets/bro_intros.rs && echo IDENTICAL
  ```
  Expect `IDENTICAL`.
- [ ] Add an empty `EXTRA_SHEETS` table and its extraction loop to `scripts/extract_bro_defs.py`. Repeat the command above. Expect `IDENTICAL`.
- [ ] Add `extra` to `PlayerSprites` and `extra: Vec::new()` to the literals in `src/doodads.rs`, `src/intro.rs` and `src/player/tests/mod.rs`.
- [ ] Add the hooks and call them from `update_player` and `update_player_life`. Do not add a parameter to `update_player` or `update_special_buffs`. Delete `brochete_handled_special`.
- [ ] Add `BroEntityEnv` and the harness functions of C7.
- [ ] Add the capture hooks `BF_AUTO_FIRE=tap` and `BF_AUTO_MELEE=1` of C9 to `read_player_input` (`src/input.rs:51-64`). `BF_AUTO_FIRE=1` keeps its behaviour. Run `make build` and `shot hooks 1.62 BF_BRO=9 BF_AUTO_FIRE=tap`. Expect an `OK` line and a frame with bullets in flight.
- [ ] Update both documents: the prefab value beats the C# default; a method counts only if the shipped game can reach it, with Dirty Brory's bat as the example; new bros use nested state, hooks and `EXTRA_SHEETS`; the four capture hooks. In the guide, replace "flat fields" in section 3 and `16..47` in the first line.
- [ ] Run both tests again. Expect 1 passed for each command. Run `cargo test --locked brochete_`. Expect every existing Brochete test to pass.
- [ ] Commit: `Repair bro sheet generator and add per-bro hooks, extra sheets and BroEntityEnv`.

### T1.2 (`heavy`): Shared P1 building blocks

**Files**
- Create: `src/player/bros/ground_wave.rs`, `src/player/bros/electric_zap.rs`, `src/player/bros/punch.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/weapons.rs`, `src/player/specials.rs` (`:573-588`), `src/player/mod.rs`, `src/doodads.rs` (`resolve_doodad_hits`), `src/main.rs`, `src/vfx.rs`
- Test: `src/player/tests/bros.rs`

**Interfaces**
- C4 in full. `resolve_doodad_hits` has 15 parameters. `Option<ResMut<StrikeHits>>` is the 16th and last. Do not use `ResMut<ActiveSpecialBuffs>` there: `EnemyClock` already borrows that resource.
- `StrikeBox.half` replaces the fixed 10 x 10 box that `resolve_doodad_hits` uses for bullets without a sprite. `StrikeBox.force` replaces `bullet.vel` for the corpse launch.
- `#[derive(SystemParam)] pub struct ShotEnv<'w> { pub cutscene, pub fail, pub buffs: Option<ResMut<'w, ActiveSpecialBuffs>> }` in `src/player/weapons.rs` replaces the `cutscene` and `fail` parameters of `update_bullets`, which is at the limit of 16.
- `pub type BroShotQuery = (Option<&'static StrikeBox>, Option<&'static mut ShockWaveState>)` in `src/player/bros/mod.rs` is one nested element of the `update_bullets` query. Later tasks append their shot states to it. `update_bullets` despawns every `StrikeBox` without moving it.
- `ShockWaveState { full_life: f32, last_pierce: i32 }` steps the `BulletShockWave` class.
- `ground_wave.rs`: `ExplosionGroundWave` component, `WaveKind { Poof, Stun, Musical, Giant }`, `spawn_ground_wave(commands, kind: WaveKind, origin: Vec2, range: f32, left: bool, right: bool) -> Entity`, system `update_ground_waves`.
- `electric_zap.rs`: `ElectricZap` component, `ZapStyle { reposition: (f32, f32) }`, `spawn_zap(commands, from: Vec2, to: Vec2, style: ZapStyle, seed: u32) -> Entity`, system `update_electric_zaps`.
- `punch.rs`: `PunchState`, `PunchParams { damage: i32, force: Vec2, jetpack: bool }`, `DEFAULT_PUNCH`, `start_punch(ctx: &mut BroCtx, params: &PunchParams)`, `tick_punch(ctx, params)`, `punch_movement(ctx, run_speed)`, `punch_cell(b) -> (usize, usize)`, `cancel_punch(b)`. State field: `ActiveSpecialBuffs.punch`.

**Constants**

| `WaveKind` (prefab) | `waveRate` | `verticalRange` | `maxHeightLoss` | `ignorGapCount` | Effect per 16 px column |
| --- | --- | --- | --- | --- | --- |
| `Poof` (`ExplosionGroundWave`) | 0.11 | 32 | 15 | 0 | Dust only |
| `Stun` (`ExplosionShockWave`) | 0.18 | 64 | 8 | 1 | Knock radius 32, force (250, 80); stun 1.2 s |
| `Musical` (`ExplosionMusicalShockWave`) | 0.18 | 64 | 8 | 1 | Same as `Stun`, shake 0.3 |
| `Giant` (`ExplosionShockWave Giant`) | 0.08 | 80 | 16 | 2 | 15 damage, half (8, 24), force (0, 100); damages ground; crosses air when `createAirWaves` is set; shake 0.4 |

- Shock wave shot: `damage` 3, `life` 0.11, `size` 6, 3 penetrations, -1 damage per hit, sprite alpha `min(1, (1 - life / full_life) * 3)`.
- Zap prefab: `MaxDeviation` 2, `MaxLife` 0.15, reposition 0.04..0.07 for Brolander and 0.03..0.033 for Broden.
- Punch (`BroBase.cs:870-1152`): cells `(25 + clamp(FL, 0, 8), 8)`, step 0.025, holds FL1 +0.0334, FL3 +0.0334, FL5 +0.1002, ends at FL7. One hit at FL3, center `(X + 13*dir, Y + 8)`, half (6, 12), damage 4, force `(250*dir, 250)`. Doodad damage 3, terrain damage 2. A second press after FL4 queues a follow-up that restarts at FL1 after 0.08 s.
- Punch movement: speed `dir * run_speed` until FL4, then 0. With a target in range (nearest entry of `StrikeHits.enemies`), `vx = (target_x - 8*dir - X) / 0.1`, limited to 1.7 x run speed.

**Steps**
- [ ] Write the failing tests:
  - `strike_box_uses_its_own_half_extents`: a strike with half (6, 12) kills a Mook whose centre is 14 px away horizontally and misses one that is 30 px away. `StrikeHits.hits` holds one entry with `killed == true`, and `StrikeHits.enemies` holds the survivor.
  - `ground_wave_giant_climbs_one_step_and_stops_at_range`: on a floor with a one-cell step, a right-only `Giant` wave of range 48 kills a Mook at +40 px and leaves Mooks at -40 px and +100 px alive. The entity is gone after 1.0 s.
  - `shock_wave_loses_one_damage_per_hit`: a 3-damage wave through three heavy Mooks (`hp` 8) leaves 5, 6 and 7 hp, then despawns.
  - `electric_zap_expires_after_max_life`: the entity exists after 0.10 s and is gone after 0.20 s.
- [ ] Run `cargo test --locked strike_box_ ; cargo test --locked ground_wave_ ; cargo test --locked shock_wave_ ; cargo test --locked electric_zap_`. Expect red for each.
- [ ] Implement `StrikeBox`, `StrikeHits`, `spawn_strike`, `strike_wall` and `damage_ground`. Take the cell, barrel, bridge and collapse handling from `try_knife_terrain` (`src/player/bros/rambro.rs:625`). Leave that function unchanged.
- [ ] Let any id with `whip_deflect_half > 0` use the custom deflect box in `src/player/specials.rs:573-588`. Indiana's result must not change.
- [ ] Implement the three modules. Register `update_ground_waves` and `update_electric_zaps` as the new group in `src/main.rs` and in `bro_app`. Insert `StrikeHits` in `src/main.rs`.
- [ ] Run the four commands again. Expect 1 passed for each.
- [ ] Commit: `Add strike boxes, ground waves, electric zaps, shock wave shots and punch melee`.

### T1.3 (`heavy`): Bronan (`id = 17`)

**Files**
- Create: `src/player/bros/bronan.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs` (`:1041-1057`, `:1192-1262`), `src/player/specials.rs`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BronanState { charging, hold_time, gun_frame, gun_counter, slam: SlamPhase, slam_frame, slam_counter, smash: SmashState }`.
- `SmashState`, `SmashParams { uppercut_add: Vec2, landing_half: Vec2, wave_range: f32 }`, `BRONAN_SMASH`, and `start_smash`, `tick_smash`, `smash_movement`, `smash_cell`, all `pub(crate)`. T8.3 calls them for Tank Bro.
- `start_slam(ctx)`, `tick_slam(ctx, on_air: fn(&mut BroCtx)) -> bool`, `slam_cell`, `pub(crate)`. T7.4 calls them for Bro Caesar.
- Data row: `17: (None, "ExplosionGroundWave", 0, 0.0)`.

**Constants**
- Swing (`BronanTheBrobarian.cs:434-466`): starts at gun frame 17. Step 0.0333 s while hold < 0.6 s, 0.0252 s while < 1.6 s, then 0.0121 s; 0.05 s longer at frames >= 15. At frame 4 with Fire held, the swing loops back 5 frames and `hold_time` grows by 5 steps. Release at frames 4..=15 fires at `(X + 15*dir, Y + 14)`.
- Wave speed `250 * f * dir + vx`: `f` is 1/3 when hold <= 0.6 s, 2/3 when > 0.6 s, 1 when > 2.0 s. With `mash = floor(hold * 3)`, bonus damage is `clamp(mash * mash * 3, 0, 30)`.
- `life` +0.075 above 4 s and +0.075 more above 6 s. Above 6 s add a `Giant` wave of range 72. `mash > 2` adds a one-sided `Stun` wave at `X - 6*dir` with range `48 + clamp(mash - 2, 0, 11) * 8`. `mash > 5` shakes 0.4.
- Release on the ground gives `vy` 95 and a 20 px/s backward push.
- Ground swing: damage 3, radius 8. Prefab `enemySwordDamage` is 0, so the blade itself never hurts units.
- Special (`:111-157`, `:268-297`): `damage_ground` 20, radius 16. Leap `vy` 210, `vx` 90 (280 and 200 while dashing). Damage immune and half gravity until landing is ready. Cells `(0..=8, 7)`: FL0 lasts 0.18 s, then 0.034 s, FL2 repeats until landing. Landing spawns a `Giant` wave of range 144 at `X - 12*dir`, facing side only, ammo -1, `vy` 50, 0.4 s lock, ends at FL10.
- Smash melee (`meleeType` 10): uppercut cells `(24 + clamp(FL, 0, 8), 8)`, hit at FL3..=5, FL4 hold 0.066, damage 4, force `(vx + 10*dir, vy + 750)`, ends FL7. In the air: cells `(24 + clamp(FL, 0, 8), 10)`, FL4 hold 0.3, max fall x 1.3; landing 10 damage half (64, 20) force (300, 240), `damage_ground` 15 radius 25, `Poof` wave 80, invulnerable 0.2 s.
- The uppercut does not alternate. `punchCount` is only read, never written (`BronanTheBrobarian.cs:15`, `:524`), so row 8 is the only grounded row.

**Steps**
- [ ] Write the failing tests:
  - `bronan_three_charge_levels_give_three_wave_speeds`: hold Fire 0.1 s, 1.0 s and 2.4 s in fresh apps. The `BulletShockWave` speeds are 83.3, 166.7 and 250 (tolerance 1). Damage at 0.1 s is 3.
  - `bronan_slam_sends_one_giant_wave_forward`: special spends 1 ammo on landing, spawns exactly one `Giant` wave with `left == false`, kills a Mook at +60 px and spares one at -60 px.
  - `bronan_uppercut_hits_on_frame_three_and_air_smash_blasts_on_landing`: no hit before 0.075 s, a kill by 0.20 s; from the air, two Mooks within 40 px die on landing.
  - `clear_modes_resets_late_roster_state` (C2).
- [ ] Run `cargo test --locked bronan_`. Expect red.
- [ ] Edit the data row. Regenerate (C6). Expect `changed ids: ['17']`.
- [ ] Implement the module and its hook arms. Delete `bronan_charging`, `bronan_charge_time`, the Bronan branches in `update.rs` and the `GroundShockwave` arm in `specials.rs`.
- [ ] Correct item 7 of `early_roster_audit_parity_brommando_broracus_macbrover_dredd_indiana_ash_bronan` (`src/player/tests/bros.rs:4`) to the new swing.
- [ ] Run `cargo test --locked bronan_`. Expect 3 passed. Run `cargo test --locked clear_modes_`. Expect 1 passed.
- [ ] Commit: `Bring Bronan (id 17) to 1-to-1 original parity`.

### T1.4 (`heavy`): Broheart (`id = 28`)

**Files**
- Create: `src/player/bros/broheart.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs`, `src/main.rs`, `src/assets/mod.rs`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`, `src/player/tests/mod.rs`

**Interfaces**
- `BroheartState { gun_frame, gun_counter, disarmed: bool, throw_frame, throw_counter, freedom_time, aura_radius, aura_tick }`.
- `BroveheartSword { vel, drop_delay, stuck, landed, hit_tick, rotation }` component and system `update_broveheart_sword`. The system steps the sword, performs the pickup and applies the FREEDOM panic to `MookExtra.panic`.
- Data row: `28: ("swordPrefab", "BroveheartSword", None, 0.0)`. This gives prefab damage 4. Extra sheet: `("BROVEHEART_gun_anim_disarmed", "bros/28_gun_disarmed.rgba")`, `EXTRA_DISARMED = 0`.

**Constants**
- Armed gun: 48 x 48 cells, offset (+5, +4). Disarmed gun: 32 x 32, offset (+3, 0).
- Swing (`BroveHeart.cs:460-572`): prefab `fireRate` 0. Gun frame 6 lasts 0.05 s (0.0334 s in FREEDOM), frame 5 lasts 0.125 s (0.034 s) with feet frozen on the ground, frame 4 strikes once, then 0.05 s per frame. Minimum `|vx|` is 60 while striking.
- Hits: prefab `groundSwordDamage` 10 on a 36 px ray, `enemySwordDamage` 8 with radius 21 at `(X + 5*dir, Y + 6)` and `(X + 8*dir, Y + 12)`, force (420, 360). Extra ground damage: 6 radius 17 at (+9, +9) and 4 radius 8 at (+20, +5).
- Disarmed: step 0.034 s, 20 px rays, terrain damage 1, unit damage 2 (radius 12) and 5 (radius 12 at Y + 6), force (200, 160).
- FREEDOM (`:401-456`): 6.7 s. First tick at 0.15 s. Aura radius starts at 24, +4 every 0.0667 s up to 96 while more than 2 s remain, then -4 down to 32. Panic lasts 1 s per tick.
- Throw (`:699-800`): step 0.025 s; cells standing `(25 + clamp(FL, 0, 6), 0)`, jumping or dashing `(17 + clamp(FL, 0, 6), 5)`. FL4 throws at `(X + 6*dir, Y + 15)` with `(270*dir, 0)`, or `(50*dir, -25)` with Down held. Disarmed from FL6.
- Sword prefab: damage 4, size 12, `dropDelay` 0.31 (C# default 0.2), spin 1800 deg/s, gravity 600 after the delay, wall bounce `(-0.2*vx, 200)`, floor stick when the 11 px tip is in ground, one hit pass per 0.034 s, deflects within 16 px, no lifetime. Pickup when landed or stuck, `|dx| < 9` and `|dy| < 14` measured from `Y + 10`.

**Steps**
- [ ] Write the failing tests:
  - `broheart_claymore_strikes_once_per_swing_without_projectile`: one Fire press produces 0 visible bullets, one Mook with `hp` 8 at +20 px dies, and no hit happens before 0.17 s.
  - `broheart_throws_sword_fights_with_fists_and_picks_it_up`: melee spawns one `BroveheartSword` with speed 270; a Fire press while disarmed deals 2 or 5 damage, not 8; walking onto the landed sword clears `disarmed`.
  - `broheart_freedom_panics_mooks_for_six_point_seven_seconds`: a Mook at 80 px has `panic > 0` at 3 s; `freedom_time` is 0 after 6.8 s; ammo -1.
- [ ] Run `cargo test --locked broheart_`. Expect red. The existing `broheart_zero_fire_rate_does_not_hang` matches this filter too.
- [ ] Edit data and regenerate. Expect `changed ids: ['28']`.
- [ ] Implement the module, the hook arms and the system. Add `update_broveheart_sword` to the group in `src/main.rs` after `update_ground_waves`. Despawn the sword when `env.owner_is(28)` is false. Delete the `FreedomWarcry` arm.
- [ ] Review `broheart_zero_fire_rate_does_not_hang` (`src/player/tests/mod.rs:1114`): keep the no-hang check, replace the bullet expectation with a strike expectation.
- [ ] Run `cargo test --locked broheart_`. Expect 4 passed.
- [ ] Commit: `Bring Broheart (id 28) to 1-to-1 original parity`.

### T1.5 (`heavy`): Brolander (`id = 31`)

**Files**
- Create: `src/player/bros/brolander.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs` (`:699`, `:1049`), `src/player/update.rs`, `src/player/specials.rs`, `src/input.rs`, `src/main.rs` (`spawn_hud` call), `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BrolanderState { gun_frame, gun_counter, kills: u32, zapping: bool, zap_frame, zap_counter, zaps: u32, zap_angle: f32, resurrect_timer: f32, punch_charge: f32 }`.
- `starting_ammo(def: &BroDef) -> u8` in `src/player/mod.rs`: 0 for id 31, `def.special_ammo.max(1)` for all others. `spawn_player`, `apply_bro_switch` and the HUD setup call it.
- Data row: `31: (None, "ElectricZap", 0, 0.0)`.

**Constants**
- Swing (`TheBrolander.cs:473-544`): gun frame 7, step 0.0334 s, strike at frame 4 from `(X + 15*dir, Y + 6.5)`. Prefab ground damage 5, enemy damage 4, half (14, 9) at `(X + 4*dir, Y + 4)`, force (100, 100). One extra pass each above 5, 12 and 25 kills. On the ground a swing gives `vy` 95.
- **No projectile.** Only `Blade.RunGun` (`Blade.cs:459-465`) spawns `BulletShockWave`, and `TheBrolander.RunGun` (`:485-544`) overrides it.
- Kills (`:207-227`): +1 per kill, +3 when `max_hp >= 10`. Ammo is `min(kills / 5, 5)`. With `n = ammo * 5`: speed x `0.85 + clamp(0.035*sqrt(n) + 0.012*n, 0, 0.66)`, jump x `0.95 + clamp(0.025*sqrt(n) + 0.002*n, 0, 0.5)`. Ground damage 5, 10 at `n >= 10`, 20 at `n >= 25`.
- Quickening (`:345-444`): cells `(FL, 10)` for FL < 7 at 0.045 s, then `(7 + (FL - 7) % 3, 10)` at 0.025 s. A mirrored zap pair when `FL > 3 && FL % 3 == 0`, angle +0.14 rad up to pi/2, range 100, damage 5. Every 15 zaps cost 1 ammo and 5 kills. Ends on release or at 0 ammo. Invulnerable for 0.45 s per tick, deflect half 48.
- Special is held, but `PlayerInput` has no held flag for Special. Add `special_held: bool` to `PlayerInput` in `src/input.rs`, filled from the same keys as `special_just_pressed`.
- Resurrection (`:557-607`): needs 2 or more ammo at death, happens after 2.6 s, `vy` 260, invulnerable 0.5 s, ammo and kills become 0, no life is spent.
- Punch: `PunchParams { damage: 5, force: (120, 100) }`; with 2 or more ammo damage 15, force (250, 250).

**Steps**
- [ ] Write the failing tests:
  - `brolander_starts_empty_and_gains_one_charge_per_five_kills`: `player_ammo` is 0 at spawn and after a bro switch to 31; it is 1 after 5 kills; `stat_scale(31, ..).0` is 0.85 at 0 kills and above 0.98 at 5 kills. No visible bullet ever spawns.
  - `brolander_resurrects_only_with_two_charges`: killed with 1 ammo, he loses a life; killed with 2 ammo, he stands again after 2.7 s with 0 ammo and the same lives.
  - `brolander_quickening_drains_while_held`: with 2 ammo and Special held, `ElectricZap` entities appear in pairs, a Mook at 60 px dies, and release ends the special within 0.1 s.
- [ ] Run `cargo test --locked brolander_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['31']`.
- [ ] Implement the module, the hook arms, `intercept_death` for 31 and `special_held`. Delete the `QuickeningStorm` arm.
- [ ] Run `cargo test --locked brolander_`. Expect 3 passed.
- [ ] Commit: `Bring Brolander (id 31) to 1-to-1 original parity`.

### T1.6 (`heavy`): Xebro (`id = 35`)

**Files**
- Create: `src/player/bros/xebro.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/weapons.rs` (`:71`, `:227`), `src/player/specials.rs` (`:2172`)
- Test: `src/player/tests/bros.rs`, `src/player/tests/mod.rs`

**Interfaces**
- `XebroState { gun_frame, gun_counter, flipping: bool, flip_frame, flip_counter, chakram_out: bool, chakram_caught: bool }`.
- `ChakramState { dir: Vec2, speed: f32, bounces: u8, returning: bool, hidden_for: f32, last_pierce: i32 }` component, appended to `BroShotQuery`. `step_chakram(...) -> ShotOutcome` with `pub enum ShotOutcome { Keep, Despawn, Caught }` in `src/player/bros/mod.rs`. On `Caught`, `update_bullets` sets `buffs.xebro.chakram_caught` through `ShotEnv`; `run_frame` then adds 1 ammo.
- The data row stays: `35: ("chakramPrefab", "Chakram", None, 0.0)`.

**Constants**
- Gun: 48 x 48 cells, offset (+5, +4). Swing (`Xebro.cs:497-666`): gun frame 8, step 0.04 s, sound at 6, feet freeze at 5, damage at 4 with 32 px rays, sweep below 4. Ground damage 4, enemy damage 5, radius 16 at `(X + 5*dir, Y)` and `(X + 8*dir, Y)`, force (120, 150), extra ground 3 radius 6 at (+18, +7).
- Flip attack (`:147-212`, `:250-420`): Fire plus a direction, not ducking, no wall within 24 px, gun frame <= 4. Grounded start: FL3, `vy` 160 x 1.2 at launch, speed x 1.33. Airborne start: FL2, `vy` 160. Cells `(19 + FL % 12, 10)`, 0.025 s, gravity x 0.7, invulnerable 0.5 s. Fire during the flip: damage 5, radius 19 at `(X + 5*dir, Y - 5)`, force (220, 260). A press within 0.2 s of landing chains the next flip.
- Chakram prefab: start speed 140, max 200, acceleration 400, damage 6, size 5, `bouncesToReturn` 6, `maxTargetsToKillToReturn` 6, `offScreenReturnDelay` 1.5 s, panic radius 32, never expires. Spawn at `(X + 6.5*dir, Y + 6.5)`, direction `(dir, -1)` normalised.
- Returns after 6 bounces or after a unit hit. Can be caught after more than 1 bounce or while returning, `|dx| < 9` and `|dy| < 14` from `Y + 10`. It dies when Xebro dies.
- Melee: punch (`DEFAULT_PUNCH`). While the Chakram is out, melee starts the flip attack.

**Steps**
- [ ] Write the failing tests:
  - `xebro_sword_reaches_thirty_two_pixels_without_projectile`: a wall cell at 32 px loses 4 hp on one swing; no visible bullet spawns; no damage before 0.16 s.
  - `xebro_chakram_flies_diagonally_down_and_catch_returns_ammo`: ammo goes from 1 to 0 on the throw, first velocity has `vx > 0` and `vy < 0` with equal size, ammo is 1 after the catch.
  - `xebro_fire_with_direction_starts_flip_and_melee_flips_while_chakram_is_out`: `flipping` is true, feet rise above 20 px, and the cell row is 10.
- [ ] Run `cargo test --locked xebro_`. Expect red.
- [ ] Implement the module. Remove `Chakram` from `chakram_def` and from the shared return branch at `src/player/weapons.rs:227`. Boomerang stays there until T3.3.
- [ ] Rewrite `chakram_returns_to_xebro_and_is_caught` (`src/player/tests/mod.rs:59`) with `bro_app(35)`: throw through input, bounce on a floor and a wall, catch.
- [ ] Run `cargo test --locked xebro_`. Expect 5 passed: 3 new, the rewritten Chakram test, and the existing `xebro_sword_hitbox_hits_multiple_mooks`.
- [ ] Commit: `Bring Xebro (id 35) to 1-to-1 original parity`.

### T1.G (`gate`): P1 verification

**Files:** Modify `ROADMAP.md`, `README.md` (`:79`, `:91`).

- [ ] Run `make check && make build && make verify-level`. Expect exit code 0.
- [ ] Capture and inspect (C9):
  ```bash
  for id in 17 28 31 35; do shot "p1-$id-fire" 1.7 BF_BRO=$id BF_AUTO_FIRE=tap; done
  for id in 17 28 31 35; do shot "p1-$id-special" 2.6 BF_BRO=$id BF_AUTO_SPECIAL=1; shot "p1-$id-melee" 1.25 BF_BRO=$id BF_AUTO_MELEE=1; done
  shot p1-28-freedom 5 BF_BRO=28 BF_AUTO_SPECIAL=1
  shot p1-31-death 3 BF_BRO=31 BF_KILL_AT=2
  ```
  Expect 14 `OK` lines. Broheart's Claymore is not clipped to 32 px. Brolander has 0 special pips, his special frame shows no zap, and he stays dead after the kill.
- [ ] Run `git diff --stat origin/master -- src/assets/bro_defs.rs` and repeat the id check of C6 with `git show origin/master:src/assets/bro_defs.rs`. Expect `changed ids: ['17', '28', '31']`.
- [ ] In `ROADMAP.md`, add one checked line per ported bro and change the open line to the remaining ids. Write the test count from `cargo test --locked 2>&1 | grep 'test result'` to `ROADMAP.md:11` and to both README lines.
- [ ] Commit: `Record P1 roster parity (17, 28, 31, 35)`. Do not start P2 while any step is red.

---

### P2: `BrocSnipes` family

### T2.1 (`heavy`): Family core and Broctor Death (`id = 45`)

**Files**
- Create: `src/player/bros/broc_snipes.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/bros/rambro.rs` (visibility and id gate), `src/player/mod.rs`, `src/player/update.rs` (`:1469-1488` and the `0 | 1` knife gates), `src/player/specials.rs` (`:1603-1678`), `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `AttackDir { Neutral, Up, Down, Forward }`.
- `BrocCombo { attack: Option<AttackDir>, attack_frame, attack_counter, has_attacked: [bool; 3], queued: bool, gun_frame, gun_counter, x_extra: f32, sprite_row: u8, pause: f32, dash: DashState }`. `DashState { active: bool, time: f32, tick: f32, lock_y: f32, target: Option<Entity>, cooldown: f32, flip_frame: Option<i32> }`.
- `ComboParams { neutral_start: i32, neutral_step: f32, strike: [i32; 3], step: [f32; 3], end: [i32; 3], cells: [(usize, usize); 3], forward_extra: f32, hit_center: [Vec2; 3], hit_force: [Vec2; 3], ground_damage: i32, enemy_damage: i32 }` and `BROC_COMBO`. Arrays use the order Up, Down, Forward.
- `run_combo(ctx: &mut BroCtx, c: &mut BrocCombo, p: &ComboParams)`, `combo_movement(ctx, c, p, run_speed) -> Motion`, `combo_cell(c, p) -> Option<(usize, usize)>`, `start_impale_dash(ctx, c) -> bool`, `tick_impale_dash(ctx, c) -> bool`, all `pub(crate)`. T2.2 and T2.3 call them.
- To satisfy the borrow checker, the callers take the state out of `fb.buffs` with `std::mem::take` and put it back after the call.
- `BrocSnipesState { combo: BrocCombo }`.
- Knife reuse: `uses_knife(id: usize) -> bool` in `src/player/bros/mod.rs` returns `true` for 0, 1 and 45. It replaces every `matches!(def.id, 0 | 1)` knife gate in `update.rs`. Later tasks add ids.
- Data row: `45: (None, "BrocSnipes", 0, 0.0)`.

**Constants** (`BrocSnipes.cs:70-112`, `:190-411`, `:424-483`, `:806-822`)

| | Up | Down | Forward |
| --- | --- | --- | --- |
| Cells | `(FL, 6)` | `(23 + FL, 7)` | `(24 + FL, 5)` |
| Step | 0.0667 s before the strike, then 0.045 s | 0.045 s | 0.045 s |
| Strike frame, active frames | 2, from 2 | 3, 3..=6 | 3, 3..=5 |
| End frame | 10, or 6 when queued | 9 | 8 |
| Start velocity | `vy` limited to 50 | `(80*dir, 150)`, gravity x 0.3 | extra `vx` 90*dir, `vy` 0, no gravity until the strike ends |
| Strike velocity | `(50*dir, 240)`, then half gravity | `(60*dir, -250)` | extra `vx` cleared at strike + 1 |
| Hit centre, radius 13 | `(+6, +12)` | `(+6, +4)` | `(+7, +7)` |
| Force | `(80*dir, 1100)` | `(120*dir, 100)` | `(420*dir, 160)` |
| Wall rays | (0.5, 1), (1, 0.5), 12 px | (0.4, -1) 14 px, (0.8, -0.2) 12 px | 9 px at +6 and +12 |

- Neutral press: gun frame 6, step 0.0334 s, gun offset +4, ground damage 2, enemy damage 5 radius 13 at `(X + 10*dir, Y + 6.5)`, ground radius 5, force (420, 360).
- Directional ground damage is 5. Each direction works once until landing. A press before strike + 1 sets `queued`.
- Deflect radius 10 at `(X + 6*dir, Y + 6)`.
- Impale dash: ammo -1, cooldown 0.55 s, 0.5 s at `(240*dir, 0)` with Y locked, invulnerable 0.3 s, deflect radius 16. Every 0.0333 s: ground damage 3 radius 8 at `(X + 16*dir, Y + 7)`, doodad damage 3, impale the first unit within 16 px of `(X + 24*dir, Y + 4)`. Cells `(23 + FL % 2, 0)`.
- Dash end: 5 damage to the impaled unit with `vy` 250..500, hero `vy = jump_force`, `vx` 0, chimney flip from FL11.
- Melee: knife.

**Steps**
- [ ] Write the failing tests:
  - `broc_snipes_each_direction_has_its_own_hit_box`: for each of the four directions in a fresh app, with the hero 40 px above the floor, a Mook at the hit centre of the table dies, and its corpse starts with the force of the same column (tolerance 5 %). All four forces differ. A Mook with feet at (+6, +22) survives the Down attack, and one with feet at (+6, -20) survives the Up attack.
  - `broc_snipes_directional_attack_works_once_until_landing`: a second Up press in the air does not raise `vy` again. After landing it does.
  - `broc_snipes_impale_dash_carries_first_mook`: ammo -1, feet move between 100 and 130 px in 0.5 s, Y changes by less than 1 px, and the Mook is dead at the end.
- [ ] Run `cargo test --locked broc_snipes_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['45']`.
- [ ] Implement the module and hook arms. Remove 45 from the placeholder branches and from the `KatanaDash` id list. Brade (6) still uses `KatanaDash`, so the arm itself stays.
- [ ] Run `cargo test --locked broc_snipes_`. Expect 3 passed. Run `cargo test --locked knife`. Expect every knife test to pass.
- [ ] Commit: `Bring Broctor Death (id 45) to 1-to-1 original parity and add the BrocSnipes combo core`.

### T2.2 (`heavy`): TheBrode (`id = 24`)

**Files**
- Create: `src/player/bros/the_brode.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs`, `src/assets/mod.rs`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `TheBrodeState { combo: BrocCombo, palm: PalmPhase, palm_frame, palm_counter, palm_tries: u8, special_delay: f32, knife_frame: Option<i32>, knife_counter }`. `PalmPhase { None, Lunge, Hit }`.
- `BRODE_COMBO: ComboParams` equals `BROC_COMBO` with a forward step of 0.033 s after the strike.
- Data row: `24: ("throwingKnife", "TheBrode", None, 0.0)`. The sprite and damage 3 belong to the thrown knife.

**Constants**
- Palm (`TheBrode.cs:27-160`): starts only when `special_delay <= 0`. Cells `(25 + clamp(FL, 0, 6), 6)`, 0.0334 s. `vx` 300*dir at FL2 and FL3 until a hit. FL3 checks half (8, 8) at `(X + 8*dir, Y + 13)`, damage 3, force `(480*dir, 220)`.
- Hit: ammo -1, invulnerable 2 s, shake 0.6. Miss: the frame repeats up to 10 tries, then `special_delay = 1.5` and no ammo is spent. Run speed is x 0.5 while delayed. Ends at FL7.
- Melee (`:196-254`): cells `(25 + clamp(FL, 0, 6), 8)`, 0.025 s. FL3 throws `ThrowingKnife` at `(X + 16*dir, Y + 10)` with `vx + 250*dir`; prefab life 0.2, damage 3. Ends at FL6.

**Steps**
- [ ] Write the failing tests:
  - `the_brode_palm_hit_spends_ammo_and_grants_invulnerability`: Mook at +20 px, ammo 5 to 4, `life.invuln` above 1.5 s.
  - `the_brode_missed_palm_delays_special_for_one_and_a_half_seconds`: no target, ammo stays 5, a second press at 1.0 s after the miss does nothing, a press at 1.6 s starts a new palm.
  - `the_brode_melee_throws_knife`: one `ThrowingKnife` bullet with speed 250 between 0.07 s and 0.13 s.
- [ ] Run `cargo test --locked the_brode_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['24']`. Update the `FivePointPalm` assertion in `bro_projectiles_match_original_prefabs` (`src/assets/mod.rs`).
- [ ] Implement the module and hook arms. Remove 24 from the placeholder branches and from `KatanaDash`.
- [ ] Run `cargo test --locked the_brode_`. Expect 3 passed.
- [ ] Commit: `Bring TheBrode (id 24) to 1-to-1 original parity`.

### T2.3 (`heavy`): BroLee (`id = 34`)

**Files**
- Create: `src/player/bros/bro_lee.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BroLeeState { combo: BrocCombo, chain_left: u8, chain_target: Option<Vec2>, airdash: AirDash }`. `AirDash { dir: Option<AttackDir>, left: bool, time: f32, delay: f32, used: [bool; 4] }`.
- `LEE_COMBO: ComboParams`.
- The chain picks its targets from `StrikeHits.enemies`.
- Data row: `34: (None, "BroLee", 0, 0.0)`.

**Constants** (`BroLee.cs:28-143`, `:365-389`, `:497-512`, `:829-1002`)
- Neutral: gun frame 11, step 0.015 s. Forward: strike frame 2, cells `(24 + clamp(FL, 0, 7), 7)` and row 8 alternately, extra `vx` 200*dir, 300*dir after a hit, 20*dir when chaining without a hit. Up: row 9. Down: row 10. During the special the first column is 0 instead of 24.
- After a hit: velocity 0 and no gravity for 0.2 s (forward), 0.25 s (down), 0.25 s at FL6 (up). All `has_attacked` flags reset.
- Special: ammo -1, `chain_left = 15`. Each step picks the nearest Mook within 64 px of the point 64 px away in the held direction (default: facing), moves at 128 px/s toward it without terrain collision, ground damage 10 radius 8 per tick. The chain continues only when the attack hit. It never leaves the hero inside a solid cell: on the last step, move back to the last free position.
- Air dash (Melee in the air): four directions, one use each until landing, prefab `airdashMaxTime` 0.225 s, delay 0.075 s, up lasts half as long. Cells `(18, 5)` in the delay, then `(0, 5)`, `(1, 5)`, `(2, 5)`. With no dash left, or on the ground, melee is the knife (add 34 to `uses_knife`).

**Steps**
- [ ] Write the failing tests:
  - `bro_lee_hit_pauses_fall_and_resets_directions`: an air kick into a Mook keeps `vy == 0` for 0.18 s, and a second forward kick is accepted before landing.
  - `bro_lee_special_stops_at_fifteen_hits`: 20 Mooks in a row with 12 px spacing and `hp` 1. Exactly 15 die. Ammo -1.
  - `bro_lee_air_dash_is_limited_per_direction_then_falls_back_to_knife`: two forward presses in the air move the hero once; on the ground Melee starts the knife.
- [ ] Run `cargo test --locked bro_lee_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['34']`.
- [ ] Implement the module and hook arms. Remove 34 from the placeholder branches and from `KatanaDash`.
- [ ] Run `cargo test --locked bro_lee_`. Expect 3 passed.
- [ ] Commit: `Bring BroLee (id 34) to 1-to-1 original parity`.

### T2.4 (`heavy`): Broden (`id = 30`) and removal of the shared dash placeholder

**Files**
- Create: `src/player/bros/broden.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs`, `src/doodads.rs` (`:1627`), `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BrodenState { shocks: u8, shock_counter, dash_time, dash_tick, dash_y, dash_cooldown, dash_target: Option<Entity>, spin_frame: Option<i32>, uppercut_frame: Option<i32>, uppercut_counter, teleport_frame: Option<i32>, teleport_to: Vec2, last_down_press: f32 }`.
- `ActiveSpecialBuffs::hides_player(&self) -> bool` in `src/player/mod.rs`: `stealth_timer > 0.0 || broden.teleport_frame.is_some()`. `update_mooks` calls it in place of `stealth_timer` (`src/doodads.rs:1627`). T6.3, T6.4 and T8.1 extend it.
- Data row: `30: (None, "Broden", 0, 0.0)`.

**Constants**
- Primary (`Broden.cs:73-93`, `:441-465`): prefab `maxElectricShocks` 4, one shock per 0.1 s. Feet slow by `1 - 25t` while 3 or more shocks remain. No steering while 2 or more remain.
- Each shock: damage 3 half (20, 10) at `(X + 9*dir, Y + 4)`, force (25, 25). Then the nearest Mook within `lightningRange` 60 + 35 gets a zap with damage 3, force (50, 25), and branches up to 2 levels within `chainLightningRange` 50. Without a Mook, a wall within 72 px gets 8 damage. Otherwise the zap is only visual. Enemy bullets in half (32, 12) are destroyed. Zapper offset (-12, -8).
- Dash (`:130-216`): ammo -1, cooldown 0.55 s, 0.5 s at 240*dir, cell `(11, 8)`, deflect radius 16, ground damage 3 radius 12 at `(X + 4*dir, Y + 7)`; a wall after 0.2 s ends it. Impale radius 8 at `X + 12*dir`. End: ground damage 15 radius 24 at `(X + 6*dir, Y + 7)`, impaled unit 5 damage (+10 heavy), `vy = jump_force` for 0.11 s, push 170 px/s backward, spin cells `(11 + 9 - FL % 10, 9)` at 0.025 s until landing.
- Uppercut (`:500-558`, `meleeType` Custom): cells `(22 + clamp(FL, 0, 9), 7)`, 0.033 s, hits at FL5 and FL6, radius 9 at `(X + 8*dir, Y + 16)`, damage 8, force `(vx + 80*dir, vy + 700)`, FL7 hold 0.066, terrain damage 10, ends FL9.
- Teleport (`:219-331`): Down twice within 0.2 s. Cells `(FL, 12)` for FL 1..=12, then `(25 - FL, 12)`, 0.025 s. At FL12: +5 px, `vy` 160. Target: a Mook within (32, 32), else within (90, 44), at 24, 14 or 8 px behind it. Else the first free cell at 60, 44, 72, 88, 28, 12 or 6 px (rows ±1). Hidden and invulnerable until FL25.
- Keep one original quirk: the check for a free cell uses `X + 60` without `dir`.

**Steps**
- [ ] Write the failing tests:
  - `broden_press_fires_four_branching_shocks`: one press gives 4 shocks over 0.4 s; a Mook at 50 px and one 40 px behind it both die; no visible bullet spawns.
  - `broden_dash_explodes_at_the_end_and_spins_back`: ammo -1, a wall cell loses 15 hp or breaks, `vx` is negative after the dash when facing right.
  - `broden_double_down_teleports_behind_the_nearest_mook`: Mook at +60 px; the hero ends at `x > mook_x`, faces it, and `hides_player()` is true midway. A solid wall 2 cells thick with no free cell behind it leaves the hero outside solid terrain.
- [ ] Run `cargo test --locked broden_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['30']`.
- [ ] Implement the module and hook arms. Delete all id-specific code for 24, 30, 34 and 45 from the `KatanaDash` arm. Run `grep -n "24 | 30\|30 | 34\|34 | 45" src/player/specials.rs src/player/update.rs`. Expect no output.
- [ ] Run `cargo test --locked broden_`. Expect 3 passed. Run `cargo test --locked brade_`. Expect every Brade test to pass.
- [ ] Commit: `Bring Broden (id 30) to 1-to-1 original parity and drop the shared KatanaDash placeholder`.

### T2.G (`gate`): P2 verification

**Files:** Modify `ROADMAP.md`, `README.md`.

- [ ] Run `make check && make build && make verify-level`. Expect exit code 0.
- [ ] Capture and inspect:
  ```bash
  for id in 45 24 34 30; do shot "p2-$id-fire" 1.6 BF_BRO=$id BF_AUTO_FIRE=tap; done
  for id in 45 24 34 30; do shot "p2-$id-special" 1.35 BF_BRO=$id BF_AUTO_SPECIAL=1; shot "p2-$id-melee" 1.25 BF_BRO=$id BF_AUTO_MELEE=1; done
  ```
  Expect 12 `OK` lines. The special frames show the dash or palm row, not the idle row.
- [ ] Repeat the id check of C6 against the P1 gate commit. Expect `['24', '30', '34', '45']`.
- [ ] Update the roster lines and the test count in `ROADMAP.md` and `README.md`.
- [ ] Commit: `Record P2 roster parity (24, 30, 34, 45)`.

---

### P3: Flame, shotgun and band

### T3.1 (`heavy`): Flame walls and Ripbro (`id = 18`)

**Files**
- Create: `src/player/bros/flame_wall.rs`, `src/player/bros/ripbro.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs`, `src/main.rs`, `src/vfx.rs`, `scripts/extract_broforce_assets.py`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `FlameWallParams { shape: FloodShape, effect: FloodEffect, max_columns: i32, max_rows: i32, total: u16, rate: f32, damage: i32, damage_shots: bool, burn_ground: bool, block_damage: i32 }`, constants `RIPBRO_WALL` and `LIFTOFF_WALL_SMALL`.
- `FloodShape { Open }` and `FloodEffect { Fire }`. T5.2, T6.2 and T6.4 add their variants, because `BombermanStyleExplosion`, `HolyWaterExplosion` and `MatildaTargettingWave` share the same stepping base class in the original.
- `WallDir { Left, Right, Any }`, `FlameWallExplosion` component, `spawn_flame_wall(commands, params: &'static FlameWallParams, origin: Vec2, dir: WallDir) -> Entity`, system `update_flame_walls`.
- `RipbroState { special_frame: Option<i32>, special_counter, ammo_delay: f32 }`.
- Data row: `18: (None, "FlameWallExplosion", 3, 0.0)`. Damage 3 is the prefab `damageAmount`.
- Shared textures in `scripts/extract_broforce_assets.py`: `FlameWallTestFlame7`, `FlameWallTestFlame4rendered`, `FlameWallTestFlame5` (32 x 32 cells, 20 frames, 0.0234 s, offset +6). `VfxSprites` gets one field for the three sheets.

**Constants**

| Prefab | columns | rows | total | rate | damage | shots | burn ground | block damage |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `RIPBRO_WALL` (`flameWallExplosion`) | 14 | 3 | 50 | 0.11 | 3 | yes | yes | 2 |
| `LIFTOFF_WALL_SMALL` (25, 27) | 3 | 2 | 30 | 0.11 | 1 | no | no | 0 |

- Flood: start in the origin cell, each step adds free neighbour cells on the allowed side. Solid cells block it. Each new cell: fire damage in radius 12 at the cell centre, force `(25 * column step, 100 * row step)`, doodad damage 1 radius 12, enemy bullets in radius 9 when `shots` is set. The wall ends when no cell is new or `total` is used up.
- Ripbro primary (`EllenRipbro.cs:22`): muzzle `(X + 12*dir, Y + 7.5)`, `(700*dir, 0)`, prefab damage 2, life 0.18, size 8, range 6.
- Special (`:27-104`): cells `(clamp(FL, 0, 6), 6)`, 0.0334 s, FL3 spawns the wall at `(X + 5*dir, Y + 9)` in the facing direction, ammo -1 0.2 s later, ends FL6. Melee: knife (add 18 to `uses_knife`).

**Steps**
- [ ] Write the failing tests:
  - `flame_wall_floods_one_side_and_stops_at_solid_cells`: `RIPBRO_WALL` to the right kills Mooks at +40 px and +120 px, spares one at -40 px and one behind a full-height wall.
  - `ripbro_plasma_leaves_at_seven_hundred`: one bullet per 0.2 s, `vx` 700, muzzle x offset 12.
  - `ripbro_special_spawns_wall_on_frame_three`: no wall at 0.08 s, one at 0.12 s, ammo is still 3 at 0.12 s and 2 at 0.35 s.
- [ ] Run `cargo test --locked flame_wall_ ; cargo test --locked ripbro_`. Expect red.
- [ ] Extract the three textures with `make extract-assets`. Regenerate. Expect `changed ids: ['18']`.
- [ ] Implement both modules. Add `update_flame_walls` to the group after `update_electric_zaps`. Remove 18 from the `FlameWall` arm. 29 still uses it until T6.4.
- [ ] Run the two commands again. Expect 1 passed and 2 passed.
- [ ] Commit: `Bring Ripbro (id 18) to 1-to-1 original parity and add flame walls`.

### T3.2 (`heavy`): Toll Broad (`id = 46`) and three-wave `GrenadeCluster`

**Files**
- Create: `src/player/bros/toll_broad.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/weapons.rs` (`:59`), `src/player/specials.rs` (`:1029`)
- Test: `src/player/tests/bros.rs`, `src/player/tests/mod.rs`

**Interfaces**
- `TollBroadState { fire_delay, gun_frame, gun_counter }`.
- `fire_dragon_breath(ctx: &mut BroCtx, origin: Vec2)`, `pub(crate)`. T3.3 calls it.
- `DragonPellet { hit: Vec<Entity>, puff_dist: f32 }` component, appended to `BroShotQuery`. Each pellet hits each unit once.
- `ClusterWaves { left: u8, delay: f32, force_m: f32, child: ClusterChild }` component in `src/player/specials.rs`, `ClusterChild { MolotovFire, Shrapnel }`. Only cluster grenades from 21 and 46 carry it. The child marker is `MolotovFire`.
- `pub type BroGrenadeQuery = (Option<&'static mut ClusterWaves>, Option<&'static MolotovFire>)` in `src/player/bros/mod.rs` is one nested element of the `update_grenades` query, which has 16 parameters. Later tasks append their markers to it.
- Broracus (2) keeps the existing three-bomblet arm.
- No data row changes.

**Constants**
- Shot (`TollBroad.cs:13-52`): from `(X + 10*dir, Y + 8)`, `xs = 300*dir`, `ys` random in ±20, fire delay 0.4 s, gun frame 5.
- Close blast: 1 fire damage half (18, 12) at +13; 3 damage half (11, 12) at +5, force `(600*dir, 90)`; ground 15, 10, 7, 5 radius 4 at +4, +10, +16, +22; enemy bullets destroyed in radius 10 at +7 and +21.
- Four pellets from `flameProjectiles` (life 0.35, 0.36, 0.35), prefab damage 1, and one main `FlameShotgunProjectile` (life 0.15, 3 damage per unit, knock 120):

| Pellet | `vx` | `vy` offset | Damage |
| --- | --- | --- | --- |
| 1 | 0.594 * xs | +2..+17 | 3 |
| 2 | 0.594 * xs | -2..-17 | 5 |
| 3 | 0.561 * xs | -40..-75 | 1, the prefab value |
| 4 | 0.297 * xs | 0..-15 | 5 |
| main, at +6 px | 1.2 * xs | -2..-17 | 5 |

- Pellet 3 keeps prefab damage because `TollBroad.cs:41-45` calls `SetDamage(5)` on pellet 2 again.
- Cluster prefab: 3 waves, 0.2 s apart, damage 25, range 35. Each wave throws 3 children at 90 degrees plus ±0.1, -0.2..-0.5 and +0.2..+0.5 rad, speed `200 + (40..115) * force_m`, `force_m` starts at 0.5 and grows x 1.6 per wave. The last wave ends with the normal explosion. Children: `MolotovFire` for 46 (range 48, damage 1 radius 24, burns ground radius 15), `Shrapnel` for 21 (damage 25, range 25).
- Special: normal grenade throw. Melee: knife (add 46).

**Steps**
- [ ] Write the failing tests:
  - `toll_broad_third_pellet_keeps_prefab_damage`: one press gives 5 visible bullets with damage `[3, 5, 1, 5, 5]` in spawn order and `vx` `[178.2, 178.2, 168.3, 89.1, 360]` (tolerance 0.5). The next shot comes no earlier than 0.4 s.
  - `toll_broad_close_blast_clears_enemy_bullets`: an `EnemyBullet` at +20 px is gone in the next frame.
  - `toll_broad_cluster_throws_three_waves_of_fire`: 9 children in total, first and last wave 0.4 s apart (tolerance 0.05).
- [ ] Run `cargo test --locked toll_broad_`. Expect red.
- [ ] Implement the module. Delete `toll_broad_pellets` and `toll_broad_fires_six_scattered_pellets`. Leave the Broracus part of `grenade_specials_split_and_linger` unchanged.
- [ ] Run `cargo test --locked toll_broad_`. Expect 3 passed. Run `cargo test --locked broracus_`. Expect every Broracus test to pass.
- [ ] Commit: `Bring Toll Broad (id 46) to 1-to-1 original parity with three-wave clusters`.

### T3.3 (`heavy`): BroMax (`id = 23`)

**Files**
- Create: `src/player/bros/bro_max.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/weapons.rs` (`:227`), `src/player/specials.rs` (`:1907`)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BroMaxState { shotgun: TollBroadState, throw_frame: Option<i32>, throw_counter, grab_frame: Option<i32>, grab_counter, caught: bool }`.
- `BoomerangState { fly_time: f32, apex_time: f32, returning: bool, dropped: bool, hit_tick: f32, hits: u8, start_x: f32, age: f32, last_pierce: i32 }`, appended to `BroShotQuery`, with `step_boomerang(...) -> ShotOutcome`.
- Data row unchanged: `23: ("boomerang", "Boomerang", None, 0.0)`.

**Constants**
- Primary: `fire_dragon_breath`, gun offset +3 (prefab `gunSprite` offset).
- Throw (`BroMax.cs:21-67`): boomerang at `(X + 6*dir, Y + 15)`, prefab speed 240, damage 4, size 8.
- Boomerang prefab: `returnTime` 0.25, `holdAtApexDuration` 2.0, `returnLerpSpeed` 2. After `returnTime`, `vx -= speed * t * 2`. At the apex it holds; each hit takes 0.2 s off the hold and drains it 3 times faster, with 1 ground damage radius 6. One hit pass per 0.0667 s. A hit before the apex starts the return and scales `vx` by 0.66.
- Catch after 1.0 s or more than 2 hits, `|dx| < 9`, `|dy| < 14` from `Y + 10`: ammo +1, grab cells `(17 + FL, 4)` from FL4 down to 0 at 0.045 s. When it passes 48 px behind the start point, it drops: gravity 600, bounce (0.33, 0.4), friction 0.3. It never expires.
- Melee: punch.

**Steps**
- [ ] Write the failing tests:
  - `bro_max_fires_dragon_breath`: same damage list as Toll Broad.
  - `bro_max_boomerang_catch_returns_ammo`: ammo 3, 2 after the throw, 3 after the catch; `vx` changes sign.
  - `bro_max_missed_boomerang_drops_behind_the_start`: with the hero moved up to a ledge, the boomerang lies on the floor after 6 s and still exists.
- [ ] Run `cargo test --locked bro_max_`. Expect red.
- [ ] Implement the module. Delete the shared Chakram and Boomerang branch at `src/player/weapons.rs:227` and the `Boomerang` arm in `specials.rs`.
- [ ] Move the BroMax part of `authentic_special_mechanics_turkey_boomerang_telefrag_rc_buggy_and_bond` (`src/player/tests/bros.rs:1206`) to the new constants, or delete it because `bro_max_boomerang_catch_returns_ammo` covers it.
- [ ] Run `cargo test --locked bro_max_`. Expect 3 passed.
- [ ] Commit: `Bring BroMax (id 23) to 1-to-1 original parity`.

### T3.4 (`heavy`): Desperabro (`id = 40`) and his band

**Files**
- Create: `src/player/bros/desperabro.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs` (`:2275`), `src/doodads.rs`, `src/main.rs`, `src/assets/mod.rs`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `DesperabroState { hand: i8, hand_reset: f32, fire_delay, serenade_time: f32, dance_tick, guitar_frame, idle_time, rolling_frames: i32, roll_counter, dash_cooldown, gunfight_time }`.
- `BandMember { kind: BandKind, vel: Vec2, facing: f32, guitar_frame, fire_delay, scan_delay, fight_time, grounded: bool, life: i32 }`, `BandKind { Campa, Quino }`, system `update_desperabro_band`. Mirror the companion pattern of `src/player/bros/boondock.rs:387`.
- `MookExtra.dance: f32` in `src/doodads.rs`: a dancing Mook does not walk, turn or fire.
- Data row: `40: ("guitarGunSprite", "Desperabro", 0, 0.0)`.
- Extra sheets in this order, with indices `EXTRA_GUITAR` 0, `EXTRA_CAMPA` 1, `EXTRA_CAMPA_GUITAR` 2, `EXTRA_QUINO` 3, `EXTRA_QUINO_GUITAR` 4: `Desperabro_guitar_anim` to `bros/40_guitar.rgba`, `DesperabroSpecial1_anim` to `bros/40_campa.rgba`, `DesperabroSpecial1_guitar_anim` to `bros/40_campa_guitar.rgba`, `DesperabroSpecial2_anim` to `bros/40_quino.rgba`, `DesperabroSpecial2_guitar_anim` to `bros/40_quino_guitar.rgba`.

**Constants**
- Primary (`Desperabro.cs:246-285`): muzzle `(X + 11*dir + 6*hand, Y + 8)`. Exactly 4 pellets: `(240*dir, ±75)` and `(264*dir, ±25)`. Prefab damage 3, life 0.15. Hands alternate; delay 0.4 s after hand +1 and 0.05 s after hand -1; the hand resets after 0.2 s.
- Serenade (`:161-176`, `:509-663`): 4.2 s, ammo -1, no duck, no wall climb, guitar cells `(27 - n, 0)` at 0.0334 s. Every 0.0334 s Mooks within half (200, 64) dance for 0.2 s.
- Fire, Special or Melee during the serenade ends it early. The end blinds Mooks within 200 px, spawns a `Musical` wave of range 64 at head height, flashes hot, and jumps when grounded.
- Band: both spawn at X with `vx` ∓300 (∓30 in the air). Campa plays from guitar frame 7, fires every 0.7 s, `Rocket` 150 px/s, damage 10, range 32. Quino plays from frame 15, fires every 0.1 s, `BulletRambro` 400 px/s, `vy` ±10, damage 1. Gun cells use row 1. After the serenade they scan every 0.5 s within half (160, 16) on both sides, fire for 1.5 s, and otherwise face their default side. They can die. A new band replaces the old one.
- Death: the band fights for 5 more seconds.
- Slide roll (`:345-404`): dash start (cooldown 0.6 s) or dash plus Down (cooldown 0.7 s), 13 rolling frames, extra speed x 0.5, cells `(13 - n, 10)` at 0.025 s, deflect radius 8. A landing below -180 px/s starts a roll and adds `0.3 * |vy|`.
- Melee overrides (`:428-489`): knife with FL2 and FL3 at 0.0125 s, FL3 hold 0.066, damage 4 half (14, 24) at `(X + 8*dir, Y + 8)`, force (200, 500), ends FL7. Cells `(25 + clamp(FL, 0, 6), 0)`, or `(17 + clamp(FL, 0, 6), 5)` in a jump or dash.

**Steps**
- [ ] Write the failing tests:
  - `desperabro_fires_exactly_four_pellets`: `vx` `[240, 240, 264, 264]`, `|vy|` `[75, 75, 25, 25]`, damage 3 each. Two presses in a row come from muzzles 12 px apart.
  - `desperabro_serenade_makes_mooks_dance_and_calls_two_bandmates`: `dance > 0` on a Mook at 150 px, exactly one Campa and one Quino, serenade over after 4.3 s, ammo -1.
  - `desperabro_fire_ends_serenade_with_musical_wave`: Fire at 1.0 s spawns one `Musical` wave, and `dance` is no longer renewed. After a bro switch no `BandMember` exists.
- [ ] Run `cargo test --locked desperabro_`. Expect red.
- [ ] Edit data and extra sheets. Regenerate. Expect `changed ids: ['40']`.
- [ ] Implement the module, the system (group position after `update_flame_walls`) and the dance reaction in `update_mooks`. Delete the `MariachiSerenade` arm.
- [ ] Run `cargo test --locked desperabro_`. Expect 3 passed.
- [ ] Commit: `Bring Desperabro (id 40) to 1-to-1 original parity with Campa and Quino`.

### T3.G (`gate`): P3 verification

**Files:** Modify `ROADMAP.md`, `README.md`.

- [ ] Run `make check && make build && make verify-level`. Expect exit code 0.
- [ ] Capture and inspect:
  ```bash
  for id in 18; do shot "p3-$id-fire" 4 BF_BRO=$id BF_AUTO_FIRE=1; done
  for id in 46 23 40; do shot "p3-$id-fire" 1.55 BF_BRO=$id BF_AUTO_FIRE=tap; done
  for id in 18 46 23 40; do shot "p3-$id-special" 1.9 BF_BRO=$id BF_AUTO_SPECIAL=1; shot "p3-$id-melee" 1.25 BF_BRO=$id BF_AUTO_MELEE=1; done
  shot p3-40-band 3.5 BF_BRO=40 BF_AUTO_SPECIAL=1
  ```
  Expect 13 `OK` lines. The band frame shows three mariachis with guitars and three different sheets.
- [ ] Repeat the id check of C6 against the P2 gate commit. Expect `['18', '40']`.
- [ ] Update the roster lines and the test count in `ROADMAP.md` and `README.md`.
- [ ] Commit: `Record P3 roster parity (18, 23, 40, 46)`.

---

### P4: Burst, time and magnum

### T4.1 (`heavy`): Van Damme kick and Time Bro (`id = 19`)

**Files**
- Create: `src/player/bros/van_damme_kick.rs`, `src/player/bros/time_bro.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs` (`:1836`), `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `VanDammeKickState { active, frame, counter, kind: KickKind, hit: bool, follow_up: bool }`, `KickKind { Standing, Jumping, Split }`, field `ActiveSpecialBuffs.van_damme_kick`.
- `start_kick(ctx)`, `tick_kick(ctx, force_scale: f32)`, `kick_movement(ctx, run_speed)`, `kick_cell(b) -> (usize, usize)`, `cancel_kick(b)`, all `pub(crate)`. T4.2 calls them.
- `TimeBroState { burst_left: u8, burst_timer, fire_delay, boost_time, shot_count: u32 }`.
- The flat `burst_left` and `burst_timer` stay: Brobocop (11) reads them (`src/player/bros/brobocop.rs:627-662`). Bro 19 stops using them here, bro 20 in T4.2.
- Data row: `19: (None, "TimeBroVanDamme", 0, 0.0)`.

**Constants**
- Kick (`VanDammeBro.cs:7-150`): 0.025 s; cells `(24 + FL, 8)` standing, `(24 + FL, 10)` jumping and falling, `(24 + FL, 9)` split kick when `|vx| < 30`. FL2 jumps with `vy` 150 when grounded. FL6 hold 0.0334 (jumping: FL5 hold 0.066 in the air). One hit after FL4: half (3, 9) at `(X + 7*dir, Y)`, damage 5, force `(350 + |vx|, 250)`, `vy` part -250 for a falling jump kick. The split kick also hits at -11 px. Movement: FL0 frozen, FL1..=3 full speed, then half speed with homing. Ends after FL7; follow-up at FL7.
- Primary (`TimeBroVanDamme.cs:61-75`): muzzle `(X + 10*dir, Y + 8)`, `vx` 320*dir, `vy = -15 + n % 4 * 10 + n % 3 * 3`. One press fires the full burst of 6, one round per 0.0334 s, then delay 0.4 s. Prefab damage 2, life 0.333, size 12.
- Special (`:26-31`, `:134-150`): ammo -1, `TimeSlow.timer = 2.0`, hero boost 2.3 s. The hero runs on unscaled time: his `dt` is the real frame time, limited to 0.04 s. Death cancels the boost.

**Steps**
- [ ] Write the failing tests:
  - `time_bro_press_fires_six_rounds_then_pauses`: a one-frame press gives exactly 6 bullets within 0.25 s; holding Fire gives the 7th bullet no earlier than 0.4 s after the 6th.
  - `time_bro_special_slows_mooks_but_not_the_hero`: `TimeSlow.timer` is 2.0, the hero covers the same distance as without the special (tolerance 2 px), ammo -1.
  - `van_damme_kick_hits_once_after_frame_four`: no kill before 0.10 s, one kill by 0.20 s, a heavy Mook loses exactly 5 hp.
- [ ] Run `cargo test --locked time_bro_ ; cargo test --locked van_damme_kick_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['19']`.
- [ ] Implement both modules. Delete the `TimeSlow` arm and the id 19 burst branch. Correct the Time Bro part of `unique_bro_specials_replace_generic_grenade` (`src/player/tests/bros.rs:1102`).
- [ ] Run the two commands again. Expect 2 passed and 1 passed. Run `cargo test --locked brobocop_`. Expect every Brobocop test to pass.
- [ ] Commit: `Bring Time Bro (id 19) to 1-to-1 original parity and add the Van Damme kick`.

### T4.2 (`heavy`): Broniversal Soldier (`id = 20`) and revived allies

**Files**
- Create: `src/player/bros/broniversal.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs` (`:1843`, `:438-495`), `src/doodads.rs`, `src/main.rs`, `src/vfx.rs`, `src/assets/mod.rs`, `scripts/extract_broforce_assets.py`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BroniversalState { burst_left: u8, burst_timer, fire_delay, serum_time: f32, revive_tick, death_grace: f32, self_revive_used: bool, frenzy_kills: u32 }`.
- `ReviveBlast { origin: Vec2, range: f32, life: f32, tick: f32 }` and `RevivedAlly { vel: Vec2, facing: f32, fire_delay: f32, copy_delay: f32, offset_x: f32, grounded: bool, life: i32 }`. The system `update_revived_allies` steps both.
- `revive_corpse(commands, corpse: Entity, pos: Vec2)` in `src/doodads.rs` despawns a `MookCorpse` and spawns a `RevivedAlly` with the Mook sheet.
- Data row: `20: (None, "ReviveBlast", 0, 0.0)`. Extra sheet: `("Broniversal Soldier Gun Disarmed Anim", "bros/20_gun_disarmed.rgba")`, `EXTRA_DISARMED = 0`. The spec names this sheet, so it is extracted, but nothing draws it (C11). Shared texture: `puff_ReviveBlast` (128 x 128).

**Constants**
- Primary (`BroniversalSoldier.cs:110-117`, `:291-293`): muzzle `(X + 14*dir, Y + 8.5)`, 420*dir, `vy` ±10, 3 rounds 0.07 s apart, prefab `extraFireDelay` 0.30 s (x 0.33 with serum). Prefab damage 1, life 0.45.
- Special (`:139-218`): ammo -1, `ReviveBlast` at `Y + 8`: range starts at 20, prefab `rangeGrowRate` 170, life 0.36 s, revive tick 0.0334 s, 0.15 s pause per revive.
- Serum: prefab 6.5 s, speed 135, no gibbing, revives corpses within 15 px every 0.1 s.
- Death grace (`:425-442`): 0.66 s. Special within the first 0.6267 s while in frenzy revives him: `vy` 110, invulnerable 0.2 s, serum 0.2 s, no life lost.
- Allies copy move and fire input with a delay and keep their offset. They despawn when the bro changes.
- Kick: force 330/150 from the prefab, x 1.8 with serum. Dead cell `(0, 7)`.

**Steps**
- [ ] Write the failing tests:
  - `broniversal_burst_is_three_rounds`: 3 bullets with `vx` 420 within 0.16 s; the 4th no earlier than 0.30 s after the 3rd.
  - `broniversal_serum_lasts_six_and_a_half_seconds_and_revives_corpses`: `serum_time > 0` at 6.4 s and 0 at 6.6 s; a `MookCorpse` 40 px away becomes one `RevivedAlly` that fires when the hero fires.
  - `broniversal_can_revive_himself_in_the_death_grace`: killed with serum active, Special after 0.3 s: alive, same lives. Special after 0.65 s: one life lost.
- [ ] Run `cargo test --locked broniversal_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['20']`.
- [ ] Implement the module and the system (group position after `update_desperabro_band`). Delete `serum_timer` with its readers in `update.rs`, `specials.rs` and `mod.rs`, the id 20 burst branch and the `SuperSoldierSerum` arm. Keep `burst_left` and `burst_timer` for Brobocop.
- [ ] Run `cargo test --locked broniversal_`. Expect 3 passed. Run `grep -rn "serum_timer" src`. Expect no output.
- [ ] Commit: `Bring Broniversal Soldier (id 20) to 1-to-1 original parity with revived allies`.

### T4.3 (`light`): Trent Broser (`id = 47`)

**Files**
- Create: `src/player/bros/trent_broser.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/bros/brodell.rs` (visibility only), `src/player/update.rs`, `src/player/specials.rs`
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `run_primary(ctx: &mut BroCtx)` in the module. Trent has no lasting state, so he gets no state struct.
- The special calls `brodell::spawn_airstrike_beacon`. Its rocket pattern already matches `GrenadeAirstrike`.
- No data row: `specialGrenade` gives `GrenadeAirstrike`, damage 25, range 48.

**Constants** (`TrentBroser.cs:11-17`): muzzle `(X + 14*dir, Y + 8.5)`, `vx` 800*dir, `vy` ±30, `fireRate` 0.1, shake 0.05. Prefab damage 4, life 0.3, 2 penetrations. Melee: knife (add 47).

**Steps**
- [ ] Write the failing tests:
  - `trent_broser_fires_fast_penetrating_rounds`: `vx` 800, `|vy| <= 30`, damage 4, `pierce_left` 2, 0.1 s cadence.
  - `trent_broser_grenade_calls_five_rockets`: 5 `BombardmentRocket` entities after the beacon lands; ammo -1.
- [ ] Run `cargo test --locked trent_broser_`. Expect red.
- [ ] Implement the module and remove his placeholder branch.
- [ ] Run `cargo test --locked trent_broser_`. Expect 2 passed. Run `cargo test --locked brodell_`. Expect every Brodell test to pass.
- [ ] Commit: `Bring Trent Broser (id 47) to 1-to-1 original parity`.

### T4.4 (`heavy`): Dirty Brory (`id = 32`)

**Files**
- Create: `src/player/bros/dirty_brory.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs` (`:1050-1075`)
- Test: `src/player/tests/bros.rs`, `src/player/tests/mod.rs`

**Interfaces**
- `DirtyBroryState { rounds: u8, fire_delay, reload_delay, reload_stage: u8, gun_frame, gun_counter }` with a hand-written `Default`: `rounds` is 6, all else 0.
- No data row: `specialGrenade` gives `GrenadeMolotov`, damage 25, range 64.

**Constants**
- Primary (`DirtyHarry.cs:25-105`): muzzle `(X + 14*dir, Y + 8.5)`, `vx` 750*dir, `vy` ±10, delay 0.15 s, shake 0.15. Prefab damage 4, life 0.3, 2 penetrations.
- The 6th shot starts the reload: prefab 1.6 s, `fire_delay` 1.46. At 0.6 s left: gun frame 11 and 6 shells. At 0.45 s: reload sound. At 0.1 s: gun frame 0. A press while `fire_delay > 0.55` clicks and shows gun frame 2.
- Molotov (`GrenadeMolotov.cs`): explodes on the first bounce or on a unit within 24 px. 3 fire damage radius 12, burns ground radius 64, then 4 `MolotovFire` children at 0, 0.8, 1.6 and 2.4 rad (each + up to 0.2) with speed 210..260. Reuse `ClusterChild::MolotovFire` from T3.2.
- Melee: punch. The bat (`DirtyHarry.cs:107-204`) is unreachable, because prefab `meleeType` is `Punch`. Name it in the module header.

**Steps**
- [ ] Write the failing tests:
  - `dirty_brory_reloads_in_one_point_six_seconds_after_six_shots`: with Fire pressed every 0.2 s, 6 bullets, the 7th arrives between 1.46 s and 1.75 s after the 6th, `vx` 750.
  - `dirty_brory_melee_is_a_punch`: melee uses body row 8 columns 25..=33, deals 4 damage, and no bat row (5 or 6) appears.
  - `dirty_brory_molotov_splits_into_four_fires`: 4 children after the first bounce, ammo -1.
- [ ] Run `cargo test --locked dirty_brory_`. Expect red.
- [ ] Implement the module. Delete `dirty_shots_left`, `dirty_reload_timer` and his placeholder branches. Correct his parts of `late_roster_audit_parity_21_to_47` and `grenade_specials_split_and_linger`.
- [ ] Run `cargo test --locked dirty_brory_`. Expect 3 passed. Run `grep -rn "dirty_shots_left\|dirty_reload_timer" src`. Expect no output.
- [ ] Commit: `Bring Dirty Brory (id 32) to 1-to-1 original parity`.

### T4.G (`gate`): P4 verification

**Files:** Modify `ROADMAP.md`, `README.md`.

- [ ] Run `make check && make build && make verify-level`. Expect exit code 0.
- [ ] Capture and inspect:
  ```bash
  for id in 19 20 47; do shot "p4-$id-fire" 4 BF_BRO=$id BF_AUTO_FIRE=1; done
  for id in 32; do shot "p4-$id-fire" 1.55 BF_BRO=$id BF_AUTO_FIRE=tap; done
  for id in 19 20 47 32; do shot "p4-$id-special" 1.3 BF_BRO=$id BF_AUTO_SPECIAL=1; shot "p4-$id-melee" 1.25 BF_BRO=$id BF_AUTO_MELEE=1; done
  shot p4-20-death 4 BF_BRO=20 BF_AUTO_SPECIAL=1 BF_KILL_AT=3
  ```
  Expect 13 `OK` lines. The Broniversal special frame shows the blue blast ring.
- [ ] Repeat the id check of C6 against the P3 gate commit. Expect `['19', '20']`.
- [ ] Update the roster lines and the test count in `ROADMAP.md` and `README.md`.
- [ ] Commit: `Record P4 roster parity (19, 20, 32, 47)`.

---

### P5: Bombs and vehicle

### T5.1 (`heavy`): Broddock (`id = 21`)

**Files**
- Create: `src/player/bros/broddock.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/bros/brodell.rs` (id gate only), `src/player/mod.rs`, `src/player/update.rs` (`:1413-1424`), `src/player/weapons.rs`, `src/player/specials.rs`, `src/assets/mod.rs`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BroddockState { cooking: bool, cook_time: f32, rumbled: bool, fire_delay, gun_frame, gun_counter, special_frame: Option<i32>, special_counter, flip_frame: Option<i32>, flip_counter }`.
- `throw_arc(player: &Player, input: &PlayerInput, pos: Vec2) -> (Vec2, Vec2)` returns spawn point and velocity. Primary and special both call it.
- `CookedGrenade` marker component, appended to `BroShotQuery`. The grenade is a `Bullet` with the prefab numbers and explodes when its life ends.
- Projectile row: `ColJamesBrodock` keeps his weapon in `primaryGrenade`, not in `projectile`. In `scripts/extract_bro_defs.py`, read `primaryGrenade` for id 21 with class `GrenadePrimaryFire`, damage 15, range 40, gravity 600. Write life 1.5 in the row as the upper bound. The module sets the real fuse.
- Special row stays `GrenadeCluster` 25/35. Add `ClusterWaves` with `ClusterChild::Shrapnel` (T3.2) on spawn.
- Extra sheet: `("Col James Broddock gun_anim_cooking", "bros/21_gun_cooking.rgba")`, `EXTRA_COOKING = 0` (kind `Gun`).

**Constants** (`ColJamesBrodock.cs:31-200`)
- Press with `fire_delay <= 0`: delay 0.37 s, cooking starts, gun sheet `EXTRA_COOKING`. Release throws. Gun frame 5.
- Arc: `(X + 6*dir, Y + 10)`, `(200*dir + 0.45*vx, 95 + 0.3*max(vy, 0))`. Ducking with Down: `Y + 7`, `(60*dir + 0.45*vx, 25 + 0.3*max(vy, 0))`.
- Fuse: `(2 + r) * 0.5` s with `r` in 0..1, times `1 - cook_time / 1.5` when `cook_time > 0.15`. Damage 15, range 40, friction 0.6.
- Rumble at 1.0 s. At 1.5 s the grenade leaves by itself: jump when grounded, `vy` x 0.33 when falling, `vy` +60, somersault cells `(10 + FL % 12, 10)`.
- Death while cooking throws the grenade (`:187-194`).
- Special: gun cells `(5 - FL, 0)` at 0.0334 s, FL0 throws the cluster on the same arc, ammo -1.
- Melee: ChuckKick. Call `brodell::start_roundhouse_kick`, `apply_roundhouse_movement`, `tick_roundhouse_kick` and `roundhouse_body_frame`.

**Steps**
- [ ] Write the failing tests:
  - `broddock_cooking_shortens_the_fuse`: hold Fire 0.05 s and 0.9 s in fresh apps. The remaining life right after release is 1.0..=1.5 s and 0.4..=0.6 s. Launch velocity is `(200, 95)` for a standing hero.
  - `broddock_overcooked_grenade_leaves_by_itself`: holding Fire for 1.6 s gives exactly one bullet and `vy > 0`.
  - `broddock_special_uses_the_primary_arc`: the `GrenadeCluster` entity starts with `vel` `(200, 95)` and carries `ClusterWaves`; ammo -1.
- [ ] Run `cargo test --locked broddock_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['21']`.
- [ ] Implement the module. `run_dead` throws the cooking grenade once. Remove id 21 from the placeholder branches in `update.rs` and from the generic `Grenade` arm (`launch_x`). Correct item 21 of `late_roster_audit_parity_21_to_47` (`src/player/tests/bros.rs:256`).
- [ ] Run `cargo test --locked broddock_`. Expect 3 passed.
- [ ] Commit: `Bring Broddock (id 21) to 1-to-1 original parity with cooked grenades`.

### T5.2 (`heavy`): Demolition Bro (`id = 36`)

**Files**
- Create: `src/player/bros/demolition_bro.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/bros/flame_wall.rs`, `src/player/mod.rs`, `src/player/update.rs` (`:1425-1435`), `src/player/weapons.rs`, `src/player/specials.rs` (`:997`), `src/assets/mod.rs`, `src/vfx.rs`, `scripts/extract_broforce_assets.py`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `DemolitionBroState { bomb: Option<Entity>, detonate: bool, fire_delay, gun_frame, gun_counter, flip_frame: Option<i32>, flip_counter }`.
- `DemolitionBomb` marker component, appended to `BroShotQuery`. The second press sets `detonate`. `update_bullets` reads it through `ShotEnv`, explodes the bomb, and clears `detonate` and `bomb`. It also clears `bomb` when the fuse ends.
- `flame_wall.rs`: add `FloodShape::Cross { range: i32 }`, `FloodEffect::Blast`, `FloodEffect::Freeze` and the constants `BOMBERMAN_CROSS` and `FREEZE_CLOUD`.
- `FreezeBomb` marker component, appended to `BroGrenadeQuery` (T3.2). It selects the freeze effect. BroHard's `FlashBang` arm dispatches on `FlashBangGrenade` and stays untouched.
- Data row: remove 36 from `CUSTOM_SPECIAL_REFS`. The generator then reads `specialGrenade`: class `FlashBang`, damage 25, range 48. Shared texture: `DemolitionSpecialSpread` (16 x 16, 8 frames, 0.045 s, offset +8).

**Constants** (`DemolitionBro.cs:15-85`, prefabs `DemolitionBroBomb`, `DemolitionBroBombExplosion`, `FreezeExplosion`)
- Throw: `(X + 6*dir, Y + 6.5)`, `(100*dir + 0.7*vx, 100 + 0.5*max(vy, 0))`; ducking `vy` 30; Down in the air `vy` -300 more. Gun cell `(3, 2)`. While the bomb lives, every gun row moves 2 rows down.
- Second press while the bomb lives: detonate, gun cell `(3, 0)`, `fire_delay` 0.65 s. One bomb at a time.
- Bomb: life 3 s, damage 15, range 16, size 12, gravity 600, bounce 0.75, friction 0.995. Off screen, life is at most 0.3 s.
- Blast: `damage_ground` 6 radius 16 in the origin cell, then `BOMBERMAN_CROSS`: `maxRange` 4 cells in four directions, one ring per 0.125 s, `totalExplosions` 10, unit damage 5, ground damage 3 radius 16, knock-up 100 within 32 px, stopped by solid cells.
- When a knock gives `vy + |vx| > 250`, the hero somersaults: cells `(10 + FL % 12, 10)`.
- Freeze grenade: throw as in the generic arm, dies on the first bounce. `FREEZE_CLOUD`: `totalExplosions` 80, 0.2 s per ring, radius 24, freeze 2.5 s, panic radius 32. Use `FreezePulse`.
- Melee: knife (add 36).

**Steps**
- [ ] Write the failing tests:
  - `demolition_bro_second_press_detonates_the_bomb`: the first press spawns one bomb with velocity `(100, 100)`. The second press at 0.5 s leaves no bomb and kills a Mook 40 px away in the same row within 0.6 s. A third press before 0.65 s does nothing.
  - `demolition_bro_cross_blast_spares_the_diagonal`: Mooks at (+48, 0) and (+48, +48) from the bomb: the first dies, the second survives.
  - `demolition_bro_freeze_grenade_freezes_on_first_bounce`: a Mook within 24 px of the impact does not move for 2 s; ammo -1; it keeps full hp.
- [ ] Run `cargo test --locked demolition_bro_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['36']`. Update the `FreezeBomb` assertion in `bro_projectiles_match_original_prefabs`.
- [ ] Implement the module and hook arms. Delete the id 36 placeholder branch and the `def.class == "FreezeBomb"` arm in `src/player/specials.rs`.
- [ ] Run `cargo test --locked demolition_bro_`. Expect 3 passed. Run `cargo test --locked brohard_`. Expect every BroHard test to pass.
- [ ] Commit: `Bring Demolition Bro (id 36) to 1-to-1 original parity`.

### T5.3 (`heavy`): Bronnar Jensen (`id = 43`) and the drivable car

**Files**
- Create: `src/player/bros/bronnar_jensen.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs` (`:1436-1445`), `src/player/weapons.rs` (`:340-349`), `src/player/specials.rs` (`:664`, `:2332`), `src/assets/mod.rs`, `src/vfx.rs`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BronnarJensenState { car: Option<Entity>, drive: DriveInput, car_age: f32, explode: bool, lock_time: f32, special_frame: Option<i32>, special_counter, fire_delay, gun_frame, gun_counter }`. `DriveInput { left: bool, right: bool, jump: bool }`.
- `update_rc_cars` gets one new parameter, `Option<ResMut<ActiveSpecialBuffs>>`. It reads `drive` and `explode` and clears `car` when the car is gone. If `car` is `None` while a car exists, it despawns the car. This covers a bro switch.
- `input_locked(43, ..)` is true while `car.is_some() || lock_time > 0.0`.
- In `scripts/extract_bro_defs.py`, the gravity fallback for `GrenadeStickyPrimary` becomes 500 (`GrenadeStickyPrimary.cs:29-32`). `SachelPack` and `DemolitionBroBomb` keep 600.
- Special row stays: car damage 50, range 50.

**Constants** (`BronnarJensen.cs:24-165`, `RemoteControlExplosiveCar.cs:20-140`)
- Primary: `(X + 6*dir, Y + 10)`, `(240*dir + 0.45*vx, 75 + 0.3*max(vy, 0))`, delay 0.6 s. Sticky: life 1.5 s, damage 15, range 40, gravity 500, bounce y 0.5, bounce x 0.75, friction 0.5. It sticks to side walls and units and spins at `-2.2 * vx`.
- Special: gun cells `(5 - FL, 0)` at 0.0334 s. FL0 spawns the car at the hero with velocity `(100*dir, 100)` and ammo -1. No second car while one lives.
- Car: speed 130, jump 260, life 10 s. The hero stands still. Left, Right and Jump drive the car.
- Fire or Special later than 0.56 s after launch explodes the car. The hero stays locked for 0.25 s more.
- Blast: damage 50, range 50 on the ground; units within 50 px, and within 40 px of a point 32 px lower, force (200, 200); burn 5; five plumes; shake 1.0. Mooks within 48 px panic every 0.05 s.
- The owner's death explodes the car (`BronnarJensen.cs:157-164`).
- Melee: knife (add 43).

**Steps**
- [ ] Write the failing tests:
  - `bronnar_drives_the_car_and_explodes_it_on_the_second_press`: Special, then Right for 0.5 s: car X grows by 50..=70 px, hero X changes by less than 1 px. Fire at 0.8 s removes the car and kills a Mook 30 px from it. A press at 0.3 s does not.
  - `bronnar_car_explodes_when_its_owner_dies`: kill the hero through a fatal `EnemyBullet`; an `Explosion` with radius 50 is written at the car, and no car remains.
  - `bronnar_sticky_grenade_sticks_to_side_walls`: the grenade stops on a wall and explodes 1.5 s after launch (tolerance 0.1 s). Next shot no earlier than 0.6 s.
- [ ] Run `cargo test --locked bronnar_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['43']`. Update the gravity assertion in `bro_projectiles_match_original_prefabs` from 600 to 500 and cite `GrenadeStickyPrimary.cs:29-32`.
- [ ] Implement the module, the driven car and the death path. Delete the `RcBuggy` arm and the auto-drive code. Correct the RC buggy part of `authentic_special_mechanics_turkey_boomerang_telefrag_rc_buggy_and_bond`.
- [ ] Run `cargo test --locked bronnar_`. Expect 3 passed.
- [ ] Commit: `Bring Bronnar Jensen (id 43) to 1-to-1 original parity with a drivable RC car`.

### T5.4 (`heavy`): Broney Ross (`id = 41`)

**Files**
- Create: `src/player/bros/broney_ross.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/bros/brohard.rs` (visibility only), `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs` (`:938`, `:2306`), `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BroneyRossState { rear_hand: bool, gun_frame, gun_counter, special_frame: Option<i32>, special_counter, thrown: u8 }`.
- `SwarmSticky { index: u8 }` marker component on the special's `Grenade`, appended to `BroGrenadeQuery`. The sticky arm reads it for the fuse.
- Reuse the muzzle-flash and casing code of `brohard::fire_dual_smg`. Do not reuse its timing.
- Data row: `41: ("specialGrenade", "GrenadeSticky", None, None)`, damage 25, range 48.

**Constants** (`BroneyRoss.cs:15-170`)
- Muzzles alternate between `X + 5.5*dir` and `X + 16.5*dir` at `Y + 9.5`. Speed 450 at an angle of -0.05..+0.15 rad, `fireRate` 0.1. Prefab damage 2, life 0.22.
- Gun frame 6 for the rear hand and 3 for the front hand; the count stops at 3 while Fire is held. Gun offset +2. Ducking adds 9 columns.
- Special: cells `(17 + FL, 4)`. FL4 throws one grenade at `(X + 8*dir, Y + 8)` and returns to FL1 until 3 are thrown. Velocities `(115*dir, 105)`, `(160*dir, 130)`, `(200*dir, 155)`. Ammo -1 on the third throw.
- Each sticky has a fuse of `1 + 0.25 * index` s from the moment it sticks. A unit with a sticky panics.
- Melee: knife (add 41).

**Steps**
- [ ] Write the failing tests:
  - `broney_ross_alternates_two_muzzles`: four shots have muzzle X offsets 5.5, 16.5, 5.5, 16.5 in either phase, speed 450 (tolerance 1), 0.1 s apart.
  - `broney_ross_throws_three_stickies_one_by_one`: velocities 115/105, 160/130, 200/155 in this order, at least 0.09 s apart; ammo drops only with the third.
  - `broney_ross_stickies_explode_in_sequence`: the three `Explosion` messages are 0.25 s apart when all grenades stick in the same frame window (tolerance 0.1 s after correction for the stick time).
- [ ] Run `cargo test --locked broney_ross_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['41']`.
- [ ] Implement the module. Delete the `StickySwarm` arm and id 41 from the velocity table in `update.rs`.
- [ ] Run `cargo test --locked broney_ross_`. Expect 3 passed. Run `cargo test --locked brohard_`. Expect every BroHard test to pass.
- [ ] Commit: `Bring Broney Ross (id 41) to 1-to-1 original parity`.

### T5.G (`gate`): P5 verification

**Files:** Modify `ROADMAP.md`, `README.md`.

- [ ] Run `make check && make build && make verify-level`. Expect exit code 0.
- [ ] Capture and inspect:
  ```bash
  for id in 43 41; do shot "p5-$id-fire" 4 BF_BRO=$id BF_AUTO_FIRE=1; done
  for id in 21; do shot "p5-$id-fire" 1.85 BF_BRO=$id BF_AUTO_FIRE=tap; done
  for id in 36; do shot "p5-$id-fire" 1.7 BF_BRO=$id BF_AUTO_FIRE=tap; done
  for id in 21 36 43 41; do shot "p5-$id-special" 1.6 BF_BRO=$id BF_AUTO_SPECIAL=1; shot "p5-$id-melee" 1.25 BF_BRO=$id BF_AUTO_MELEE=1; done
  shot p5-43-death 3.4 BF_BRO=43 BF_AUTO_SPECIAL=1 BF_KILL_AT=3
  ```
  Expect 13 `OK` lines. The Bronnar special frame shows the buggy next to a standing hero. The death frame shows the car's explosion.
- [ ] Repeat the id check of C6 against the P4 gate commit. Expect `['21', '36', '41', '43']`.
- [ ] Update the roster lines and the test count in `ROADMAP.md` and `README.md`.
- [ ] Commit: `Record P5 roster parity (21, 36, 41, 43)`.

---

### P6: Hunters

### T6.1 (`heavy`): Lee Broxmas (`id = 42`)

**Files**
- Create: `src/player/bros/lee_broxmas.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/bros/brochete.rs` (visibility only), `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs` (`:1727`), `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `LeeBroxmasState { fire_count: u32, fire_delay, gun_frame, gun_counter, spray_frame: Option<i32>, spray_counter, passes_left: u8, spray_count: i32 }`.
- Make `brochete::spawn_machete` `pub(crate)`. The knives use `MacheteProjectile` and `update_brochete_machetes`. Do not call `tick_machete_spray`: that is Brochete's eight-way spray.
- Data row: `42: ("macheteSprayProjectile", "BroxmasSpecialKnife", None, 0.0)`, damage 3.

**Constants** (`LeeBroxmas.cs:32-96`, `:115-173`, `:220-351`)
- Press: `fire_delay` -0.01 when gun frame <= 3, else 0.5. The throw starts gun frame 9 at 0.0334 s per frame. Knives leave at gun frames 7, 5 and 3 from `(X + 10*dir, Y + 8..=10)` at 270*dir. Each throw shortens the next step by 0.015 s. `vy` is +20, 0 or -20 for `fire_count % 3` of 0, 1 or 2. After every third knife the delay is 0.42 s. Prefab damage 4, life 0.5, 1 penetration.
- Gun offset +5. Ducking adds 12 columns.
- Spray: the hero is frozen in place. Body cells `(4 + clamp(FL, 0, 3), 7)`. FL1, FL2 and FL3 throw one knife each. FL4 returns to FL0 while passes remain, prefab `knifeSprayCount` 4, so 5 passes and 15 knives. Step 0.0334 s, then 0.02 s. Ammo -1 at FL5.
- Knife `n` (from 0): angle `45 - 18.25 + 9.5 * (n % 3) + 4.5 * (n % 6)` degrees, mirrored for left. Spawn `(X + 10*dx, Y + 8*dy + 8)`. Speed 420, x factor 0.95..1.125, y factor 0.9..1.125. Prefab life 2.5, damage 3, gravity 1400, 2 damage to blocks.
- Damage or death stops the spray and still costs the ammo (`Stop`, `:272-293`).
- The six-frame variant (`AnimateSpecial6Frame`) needs a horizontal angle. The angle is always 45 or 135 degrees, so it is unreachable. Name it in the module header.
- Melee: knife (add 42).

**Steps**
- [ ] Write the failing tests:
  - `lee_broxmas_throws_three_knives_in_sequence`: one press gives 3 bullets with `vy` 20, 0, -20 in some rotation, at least 0.05 s apart, `vx` 270. The next series starts no earlier than 0.42 s later.
  - `lee_broxmas_spray_throws_fifteen_knives`: exactly 15 `BroxmasSpecialKnife` bullets, all with `vx > 0` and `vy > 0` at spawn, hero position unchanged (tolerance 1 px) in the air, ammo -1 at the end.
  - `lee_broxmas_death_stops_the_spray`: killed after 0.2 s: fewer than 15 knives, ammo -1.
- [ ] Run `cargo test --locked lee_broxmas_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['42']`.
- [ ] Implement the module. Delete the `MacheteFan` arm: Brochete (16) runs through the `run_special` hook, so 42 is its last user. Correct item 42 of `late_roster_audit_parity_21_to_47`.
- [ ] Run `cargo test --locked lee_broxmas_`. Expect 3 passed. Run `cargo test --locked brochete_`. Expect every Brochete test to pass.
- [ ] Commit: `Bring Lee Broxmas (id 42) to 1-to-1 original parity`.

### T6.2 (`heavy`): Broffy (`id = 39`)

**Files**
- Create: `src/player/bros/broffy.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/bros/rambro.rs` (visibility only), `src/player/bros/flame_wall.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/weapons.rs`, `src/player/specials.rs` (`:947`), `src/assets/mod.rs`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BroffyState { gun_frame, gun_counter, melee_frame: Option<i32>, melee_counter, dashing: bool, airborne: bool, melee_hit: bool, blessed: f32, revive_delay: f32, halo_time: f32 }`.
- `flame_wall.rs`: add `FloodShape::Floor`, `FloodEffect::HolyWater` and the constant `HOLY_WATER`. The effect sets `buffs.broffy.blessed = 1.7` while the hero is within 24 px of a wet cell. `BroEntityEnv.fb` gives access to the state.
- `HolyWaterVial` marker component, appended to `BroGrenadeQuery`.
- `intercept_death` arm 39: a hero with `blessed > 0` stands up after 0.75 s with the same number of lives (`TestVanDammeAnim.cs:2163-2175`, `:9768-9771`).
- Data row: `39: ("specialGrenade", "GrenadeTearGas", None, None)`, damage 25, range 48. Extra sheets in this order: `("BroffyHalo", "bros/39_halo.rgba")` as `EXTRA_HALO = 0`, `("Viscera", "bros/39_viscera.rgba")` as `EXTRA_VISCERA = 1`.
- `Viscera` is extracted because the spec lists it, but it is not drawn: only `Brochete.cs:447` reads `disembowelmentViscera`, and Broffy never runs that code. Say this in the module header.

**Constants** (`Broffy.cs:7-190`)
- Primary: press sets gun frame 7. At gun frame 3 one stake leaves from `(X + 10*dir, Y + 10..=12)` at `(400*dir, ±8)`. Prefab damage 7, life 0.19, 1 penetration. It impales like a machete. Gun offset +5. Jump force 280 comes from the data row.
- Knife: standing cells `(25 + clamp(FL, 0, 6), 0)`, hit at FL3, silent, no knock, ends FL6. Dashing or jumping cells `(17 + clamp(FL, 0, 9), 5)`, hit at FL5 when dashing, force `(300*dir, 240)`, ends FL9. FL4 and FL5 last 0.0334 s longer, the hit frame 0.066 s longer. Damage 4, half (14, 24) at `(X + 8*dir, Y + 8)`.
- Dash movement: full speed until FL3, 0.3 x speed until FL5; with a target, `0.5 * speed + 6 * dx`.
- Holy water: standing `(X + 8*dir, Y + 8)`, `(200*dir, 150)`; ducking `(X + 6*dir, Y + 3)`, `(30*dir, 70)`. It breaks on the first floor contact.
- Puddle: `totalExplosions` 7, 0.1 s per step, spreads left and right along the floor with steps of one cell up or down, lasts 27 s. A wet cell without floor below it disappears.
- Damage 5 every 0.5 s goes to hell units only. No current level contains them, so it stays out of scope. Normal Mooks take no damage.

**Steps**
- [ ] Write the failing tests:
  - `broffy_stake_leaves_on_gun_frame_three`: no bullet at 0.10 s after the press, one at 0.17 s with `vx` 400, damage 7.
  - `broffy_dashing_knife_kicks_and_standing_knife_does_not`: standing: the corpse launch velocity is 0; dashing: `vx > 250` and `vy > 200`. A heavy Mook loses 4 hp in both cases.
  - `broffy_holy_water_brings_the_hero_back`: ammo -1. Killed inside the puddle, the hero stands after 0.8 s with the same lives. Killed 100 px away, he loses one life. A Mook in the puddle keeps its hp.
- [ ] Run `cargo test --locked broffy_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['39']`. Update the `GrenadeHolyWater` assertion in `bro_projectiles_match_original_prefabs`.
- [ ] Implement the module and the puddle. Draw the halo from `EXTRA_HALO` while `blessed > 0`. Delete the `GrenadeHolyWater` branches in `src/player/specials.rs`.
- [ ] Run `cargo test --locked broffy_`. Expect 3 passed.
- [ ] Commit: `Bring Broffy (id 39) to 1-to-1 original parity with holy water`.

### T6.3 (`heavy`): Brodator (`id = 26`)

**Files**
- Create: `src/player/bros/brodator.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/bros/brobocop.rs` (visibility only), `src/player/mod.rs`, `src/player/update.rs`, `src/player/weapons.rs`, `src/player/specials.rs` (`:2054`), `src/doodads.rs`, `src/main.rs`, `src/assets/mod.rs`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BrodatorState { charge_time: f32, holding: bool, fire_delay, throw_time, stealth_time: f32, pulse_timer: f32, scanning: bool, found_target: bool, glitch_timer, glitch_frame, beeps: u8, beep_timer, beep_interval: f32, self_destructed: bool }`.
- `BrodatorTargeting { phase: CannonPhase, target: Option<Entity>, fired_at: Vec<Entity>, lock_on: f32, cooldown: f32, angle: f32 }` component on the cannon entity. `CannonPhase { Wait, Acquire, LockOn, Clear, Finish }`. System `update_brodator_targeting`. Follow the structure of `brobocop::update_brobocop_targeting`.
- `PredabroSpearState { crush_left: u8, stuck: bool, charged: bool }`, appended to `BroShotQuery`.
- `ActiveSpecialBuffs::hides_player` becomes `brodator.stealth_time > 0.0 || broden.teleport_frame.is_some()`. Delete `stealth_timer`, `spear_charging` and `spear_charge_time`.
- `intercept_death` arm 26 keeps the round running during the first 5 beeps. `run_dead` drives the beeps and reads Fire.
- Data row: `26: ("shoulderCannonBullet", "BulletPredabroShoulderCannon", None, 0.0)`, damage 10.
- Extra sheets in this order: `("PredabroShoulderCannon", "bros/26_cannon.rgba")` `EXTRA_CANNON = 0`, `("Predabro Search Ring", "bros/26_ring.rgba")` `EXTRA_RING = 1`, `("Predabro_anim glitch 2", "bros/26_glitch.rgba")` `EXTRA_GLITCH = 2`, `("PredabroTarget", "bros/26_target.rgba")` `EXTRA_TARGET = 3`, `("PredabroSymbols", "bros/26_symbols.rgba")` `EXTRA_SYMBOLS = 4`.

**Constants** (`Predabro.cs:137-740`, prefab `Predabro`)
- Spear: hold Fire to draw it, gun cell `(11, 0)`. Release throws from `(X + 14*dir, Y + 11)` (`Y + 8` ducking). Below 0.5 s: 400 px/s, damage 5, 1 penetration, crush 1. From 0.5 s: 664 px/s, damage 13, 4 penetrations, crush 2. Delay 0.4 s, throw pose 0.066 s. Life 0.3 s.
- The spear sticks in walls and heavy units 5 px deep. A crush removes the wall cell in radius 16.
- Stealth: ammo -1, 4 s, `ForgetPlayer`, glitch step 0.025 s with 8 grey levels. The radar pulse radius is `250 * min(pulse_timer, 1)`, `pulse_timer` runs at 0.9 per second.
- Targets: living enemies and enemy rockets in the pulse, on screen, in front of the hero, with a clear line (radius 3) to a point 10 px above the feet. Each target is fired at once.
- Lock: `lock_on` grows 6 per second, fires at 1.0, cooldown 0.5 s. Bullet 700 px/s, damage 10, life 1 s, shake 0.15.
- End: `pulse_timer > 3.3`, or `> 1.3` without a target. Without any target the ammo comes back (`:239-241`).
- Self-destruct: first beep after 1 s, each interval 0.2 s shorter, minimum 0.3 s. Every beep attracts Mooks within (200, 100). Fire after more than 1 beep, or beep 7, explodes: ground damage 25 radius 100, units within (150, 133), damage 25, force (100, 400).
- Melee: knife (add 26).

**Steps**
- [ ] Write the failing tests:
  - `brodator_spear_changes_prefab_at_half_a_second`: hold 0.4 s: speed 400, damage 5. Hold 0.6 s: speed 664, damage 13, `pierce_left` 4. No spear leaves while Fire is held.
  - `brodator_cannon_locks_and_kills_and_refunds_without_target`: a Mook at 120 px in front dies within 2 s, one behind him survives, and ammo is 1 after it ends. In an empty level, ammo is 2 again after 1.6 s. `hides_player()` is true while the scan runs.
  - `brodator_self_destructs_after_death`: killed, then Fire after 2 beeps: `Explosion` with radius 100. Without Fire it explodes at beep 7. Before it, no life is lost while `beeps <= 5`.
- [ ] Run `cargo test --locked brodator_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['26']`.
- [ ] Implement the module and the system (group position after `update_revived_allies`). Delete the `StealthCloak` arm and the id 26 charge code in `update.rs`. Correct item 26 of `late_roster_audit_parity_21_to_47`.
- [ ] Run `cargo test --locked brodator_`. Expect 3 passed. Run `grep -rn "stealth_timer\|spear_charg" src`. Expect no output. Run `cargo test --locked brobocop_`. Expect every Brobocop test to pass.
- [ ] Commit: `Bring Brodator (id 26) to 1-to-1 original parity with radar, shoulder cannon and self-destruct`.

### T6.4 (`heavy`): Brofessional (`id = 29`) and removal of the `FlameWall` placeholder

**Files**
- Create: `src/player/bros/brofessional.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/bros/flame_wall.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs` (`:1811`), `src/vfx.rs`, `scripts/extract_broforce_assets.py`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BrofessionalState { gun_frame, gun_counter, special_frame: Option<i32>, special_counter, melee_queued: bool, teleport: TeleportPhase, teleport_frame, teleport_counter, hold_frames: u8, target: Option<Entity>, dir: f32, stab_frame: Option<i32>, stab_counter, stab_hit: bool, melee_delay: f32 }`. `TeleportPhase { None, Out, In }`.
- `flame_wall.rs`: add `FloodEffect::Mark` and the constant `MATILDA_WAVE`. `MatildaTarget { victim: Entity, delay: f32, shots_left: u8, dir: f32 }` component. `update_flame_walls` creates and steps it.
- `can_teleport_to(grid: &TerrainGrid, from: Vec2, x: f32, max_solid: u32) -> bool` in the module.
- `ActiveSpecialBuffs::hides_player` adds `brofessional.teleport != TeleportPhase::None`.
- Mook positions come from `StrikeHits.enemies`.
- Data row: `29: (None, "MatildaTargettingWave", 0, 0.0)`. Shared texture: `TargettingWaveEffect` (16 x 64, 32 frames, 0.011 s).

**Constants** (`TheBrofessional.cs:38-606`, prefabs `MatildaTargettingWallWave`, `MatildaTarget`)
- Primary: `(X + 14*dir, Y + 9.5)`, 250*dir, `fireRate` 0.27, prefab damage 4, life 0.27. Silent: it does not alert Mooks.
- Special: cells `(25 + clamp(FL, 0, 6), 4)` at 0.0334 s, FL0 +0.033, FL4 starts the wave, then +0.2 s. Ends at FL6. Ammo -1. Spawn at `(X + 5*dir, Y + 9)`, but at most 20 px below the ceiling. Direction: held key, else facing.
- Wave: 16 columns, 3 rows, `totalExplosions` 52, 0.07 s per step, no damage of its own. Each step marks the next closest unmarked Mook within (20, 20).
- Mark: prefab `assasinationTime` 1.25 s ±30 %, then 9 damage, force `(500*dir, 201)`, up to 3 shots 0.3..0.6 s apart. Objects take 20 damage.
- Melee press while the special runs starts the melee after it.
- Teleport out: cells `(23 + clamp(FL, 0, 8), 6)` at 0.025 s. FL9 repeats while Melee is held, at most 30 frames; Up and Down are read during the first 15. Invulnerable and hidden.
- Target: with Up or Down, a Mook within (40, 96) in that direction. Else within (160, 12) in front, then (15, 12) behind, then, in the air, (100, 24) in front. Discard the target when 4 or more solid cells stand between them (`CanTeleportTo(.., 4)`).
- Arrival: 15 px behind the target, facing it; if that cell is solid or has no floor, in front of it, else on it.
- No target: Up tries 36, 48, 64 and 72 px (`vy` 125 or 160); Down tries 32, 48 and 63 px; else 32 px forward. Against a wall, 48 px if that cell is free, then 32 px, else up to the wall. Melee delay 0.5 s.
- Teleport in: cells `(28 - clamp(FL, 0, 6), 6)` at 0.033 s, 5 frames.
- Stab: starts at FL2. Cells `(21 + clamp(FL, 0, 10), 0)`, 0.025 s below FL4, then 0.033 s. Hit at FL4 (FL1 in the air), damage 8, half (24, 24) at `(X + 8*dir, Y + 8)`, force `(200*dir, 0)`. FL3 +0.045, FL8 +0.033, ends FL10.

**Steps**
- [ ] Write the failing tests:
  - `brofessional_matilda_wave_marks_then_executes`: Mooks at +60 px and +120 px live at 1.0 s after the wave and are dead at 4.0 s. A Mook at -60 px survives. Ammo -1.
  - `brofessional_teleports_behind_the_mook_and_stabs`: Mook at +100 px: hero lands at `mook_x + 15` (tolerance 2), faces left, and the Mook dies.
  - `brofessional_teleport_does_not_pass_a_thick_wall`: a 4-cell wall between hero and Mook: the hero stays on his side, outside solid cells, and the Mook lives. With a 3-cell wall he passes.
- [ ] Run `cargo test --locked brofessional_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['29']`.
- [ ] Implement the module and the mark effect. Delete the `FlameWall` arm and its enum variant: 29 is its last user.
- [ ] Run `cargo test --locked brofessional_`. Expect 3 passed. Run `grep -n "BroSpecialKind::FlameWall" -r src`. Expect no output.
- [ ] Commit: `Bring Brofessional (id 29) to 1-to-1 original parity and drop the FlameWall placeholder`.

### T6.G (`gate`): P6 verification

**Files:** Modify `ROADMAP.md`, `README.md`.

- [ ] Run `make check && make build && make verify-level`. Expect exit code 0.
- [ ] Capture and inspect:
  ```bash
  for id in 29; do shot "p6-$id-fire" 4 BF_BRO=$id BF_AUTO_FIRE=1; done
  for id in 42 39; do shot "p6-$id-fire" 1.7 BF_BRO=$id BF_AUTO_FIRE=tap; done
  for id in 26; do shot "p6-$id-fire" 1.85 BF_BRO=$id BF_AUTO_FIRE=tap; done
  for id in 42 39 26 29; do shot "p6-$id-special" 1.7 BF_BRO=$id BF_AUTO_SPECIAL=1; shot "p6-$id-melee" 1.25 BF_BRO=$id BF_AUTO_MELEE=1; done
  shot p6-26-selfdestruct 5.8 BF_BRO=26 BF_KILL_AT=2
  ```
  Expect 13 `OK` lines. The Brodator special frame shows the outline sheet, the ring and the cannon. His fire frame shows a spear in flight.
- [ ] Repeat the id check of C6 against the P5 gate commit. Expect `['26', '29', '39', '42']`.
- [ ] Update the roster lines and the test count in `ROADMAP.md` and `README.md`.
- [ ] Commit: `Record P6 roster parity (26, 29, 39, 42)`.

---

### P7: Air and minigun

### T7.1 (`heavy`): Cherry (`id = 22`)

**Files**
- Create: `src/player/bros/cherry.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs` (`:1866`), `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `CherryState { aim: Vec2, fire_counter, fire_delay, gun_frame, gun_counter, hover_sin: f32, boost_time: f32, flip_frame: Option<i32>, flip_counter, kick_frame: Option<i32>, kick_counter, kick_hit: bool }`. `Default` by hand: `aim` is `(0, -370)`.
- Data row: `22: ("rocketGrenade", "Rocket", None, None)`, damage 10, range 48. No extra sheet.

**Constants** (`CherryBroling.cs:54-590`, prefab `CherryBroling`)
- Aim directions: right key `(-160, -330)`, left key `(160, -330)`, against a right wall `(-330, -160)`, against a left wall `(330, -160)`, no key `(0, -370)`. The aim turns toward the direction by 0.2 rad (walls 0.4, down 0.3) per shot.
- `fireRate` 0.0925. For 1 s after a knock, fire runs 1.2 times faster. No fire during the somersault.
- Air shot: from `(X - 2.5*dir + 9*nx, Y - 1)` (5 instead of 9 without a side key), velocity `aim + (0.166*vx, 0.33*vy)`. Prefab damage 2, life 0.35.
- Lift per shot: `vy < 30`: `-aim.y * (0.20 + 0.12 * sin(hover_sin))`; `vy < 80`: `-aim.y * 0.15`; else `-aim.y * 0.05`. `hover_sin` starts at 3.0 and falls by 5 per second. Side push `-aim.x * 0.05` (0.025 while dashing).
- Grounded with Down or ducking: `(X + 10*dir, Y + 6)`, `(400*dir, ±20)`. Left and Right are ignored while firing.
- The gun shows only in the air, while ducking, or while its frame is above 0. Rows: ducking `(f + 12, 0)`, straight down `(f, 0)`, forward aim `(f, 1)`, backward aim `(f + 6, 1)`.
- Special: ammo -1, rocket from `(X, Y + 4)` with `1.2 * aim`, `vy -= 0.5 * aim.y`, `vx -= 0.1 * aim.x`, somersault cells `(0..=10, 7)` at 0.04 s. Ducking: rocket from `(X + 10*dir, Y + 6)`, 400*dir, push -60*dir, no somersault. Rocket life 0.62.
- Melee (knife-kick): cells `(18 + clamp(FL, 0, 11), 8)`. Frozen until FL4, 1.5 x speed and `vy` 50 until FL7, 0.8 x speed until FL13. Hits at FL9..=13: damage 8, half (10, 24) at `(X + 8*dir, Y + 8)`, 6 px lower when `vy < -60`, force `(200*dir, 500)`. A hit gives `vy` 400, invulnerable 0.2 s and a somersault.

**Steps**
- [ ] Write the failing tests:
  - `cherry_fires_down_in_the_air_and_hovers`: 40 px above the floor with Fire held for 1 s: every bullet has `vy < -300`, and the hero is higher than without Fire by at least 20 px. On the floor with Down held, bullets have `vx` 400.
  - `cherry_special_fires_rocket_and_somersaults`: ammo -1, one `Rocket` bullet with `vy` -444 (tolerance 5), `vy` of the hero grows by 185, body row 7.
  - `cherry_knife_kick_bounces_off_a_mook`: a heavy Mook (`hp` 8) at +16 px dies from one kick, and the hero gets `vy` 400.
- [ ] Run `cargo test --locked cherry_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['22']`.
- [ ] Implement the module. Delete the `SomersaultRocket` arm and `cherry_air_hover` in `update.rs`. Correct item 22 of `late_roster_audit_parity_21_to_47`.
- [ ] Run `cargo test --locked cherry_`. Expect 3 passed.
- [ ] Commit: `Bring Cherry (id 22) to 1-to-1 original parity`.

### T7.2 (`heavy`): Brocketeer (`id = 27`)

**Files**
- Create: `src/player/bros/brocketeer.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/bros/punch.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs` (`:2091`), `src/vfx.rs`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BrocketeerState { hover_time: f32, hover_sin: f32, thrust_dir: Vec2, thrust_tick: f32, flame_tick: f32, dive: DivePhase, suspended: f32, dive_tick: f32, trail_tick: f32, stamp_time: f32, stamp_frame, stamp_counter }`. `DivePhase { None, Rise, Dive }`.
- `JETPACK_PUNCH: PunchParams { damage: 10, force: (600, 250), jetpack: true }` in the module. `punch.rs` applies the jetpack movement when `jetpack` is set.
- `spawn_flame_wall(.., &LIFTOFF_WALL_SMALL, .., WallDir::Any)` from T3.1. `spawn_ground_wave(.., WaveKind::Poof, .., 80.0, true, true)` from T1.2.
- Data row: `27: (None, "TheBrocketeer", 0, 0.0)`.

**Constants** (`TheBrocketeer.cs:88-595`, prefab `TheBrocketeer`)
- Primary: the generic `BulletRambro` path. Only the prefab `fireRate` 0.27 matters.
- Jump from the ground: flame wall, `vy` +100, `hover_time` 2.2 s, `hover_sin` 20. Wall jump: only `hover_time` 2.2 s. Landing sets `hover_time` 0.
- Thrust tick 0.04 s times `0.4 + 0.3 (> 1 s) + 0.3 (> 0.5 s) + 0.2 (> 0 s)`. Direction turns by 0.133 rad toward `(0, -370)`, or `(±160, -330)` with a side key. Lift per tick: `vy < 30`: `-dir.y * (0.09 + 0.08 * sin(hover_sin))`; `< 80`: x 0.05; else x 0.016; +0.03 in the first 0.5 s. `hover_sin` falls by 12 per second.
- Special: ammo -1, not while a dive runs. On the ground: `vy` 300 and a blast-off first.
- Rise lasts 0.45 s or until `vy <= -50`. Then `vy -= 1500 * dt` with a limit of 1.25 x max fall speed, and `vx = |vy| * dir`.
- Dive: 2 damage radius 9 every 0.025 s, force `(0.3*vx, 150..220)`. Trail sprite every 0.0333 s. Invulnerable 0.35 s near the floor.
- Impact on floor or wall: units 25 damage within (80, 30), force (300, 380); `damage_ground` 15 radius 36; shake 0.9; ground wave 80. Floor: invulnerable 0.33 s, stamp cells `(6 + clamp(FL, 0, 3), 7)` at 0.09 s for 0.6 s. Wall: push 100 px/s back, `vy` +50.
- JetpackPunch (`BroBase.cs:972-1152`): damage 10, force (600, 250), terrain damage 10, hits at FL3..=5, forward push 200*dir at FL2..=4, shake 0.3. A hit gives `vy` +80 and push -90*dir.

**Steps**
- [ ] Write the failing tests:
  - `brocketeer_hover_lasts_two_point_two_seconds`: after a jump, `hover_time > 0` at 2.1 s and 0 at 2.3 s; feet stay above the floor for at least 2 s.
  - `brocketeer_dive_blasts_on_impact`: special in the air with a side drop of 80 px: `vx == |vy|` during the dive, a Mook 60 px from the impact dies, ammo -1, `life.invuln > 0` on landing. A second press during the dive costs nothing.
  - `brocketeer_jetpack_punch_throws_mooks_back`: a heavy Mook (`hp` 8) at +14 px dies from one punch, its corpse starts with `vx` 600, and the hero moves backward after the hit.
- [ ] Run `cargo test --locked brocketeer_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['27']`.
- [ ] Implement the module. Delete `jetpack_fuel`, `jetpack_fx_tick` and the `JetpackBlastOff` arm. Correct item 27 of `late_roster_audit_parity_21_to_47` and the Brocketeer part of `unique_bro_specials_replace_generic_grenade`.
- [ ] Run `cargo test --locked brocketeer_`. Expect 3 passed. Run `grep -rn "jetpack_fuel\|jetpack_fx_tick" src`. Expect no output.
- [ ] Commit: `Bring Brocketeer (id 27) to 1-to-1 original parity`.

### T7.3 (`heavy`): Seth Brondle (`id = 38`)

**Files**
- Create: `src/player/bros/seth_brondle.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/movement.rs`, `src/player/update.rs`, `src/player/weapons.rs`, `src/player/specials.rs` (`:2220`), `src/assets/mod.rs`, `src/main.rs` (camera follow only), `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `SethBrondleState { hovering: bool, hovered: bool, hover_time: f32, hover_frame, hover_counter, mouth_time: f32, bloody: bool, hanging: bool, hang_time: f32, blink_cooldown: f32, camera_from: Vec2, camera_lerp: f32 }`. `Default` by hand: `camera_lerp` is 1.0.
- `find_open_spot(grid: &TerrainGrid, target: Vec2, dir: Vec2) -> Option<Vec2>` in the module.
- `SlimeShot` marker component, appended to `BroShotQuery`.
- Mook positions come from `StrikeHits.enemies`. The kill is a `spawn_strike` with tag `"telefrag"`, damage 500, half (4, 4).
- Data row: `38: ("teleportOutAnimation", "BrondleFly", 0, 0.0)`. The sprite stays `BrondleFly_teleport`.
- Extra sheets in this order: `BrondleFly_anim Bloody` to `bros/38_bloody.rgba` `EXTRA_BLOODY = 0`, `BrondleFly_anim_mouth` to `bros/38_mouth.rgba` `EXTRA_MOUTH = 1`, `BrondleFly_anim_mouth Bloody` to `bros/38_mouth_bloody.rgba` `EXTRA_MOUTH_BLOODY = 2`, `BrondleFly_mouth_anim` to `bros/38_mouth_gun.rgba` `EXTRA_MOUTH_GUN = 3` (kind `Gun`), `BrondleFly_teleport In` to `bros/38_teleport_in.rgba` `EXTRA_TELEPORT_IN = 4`.

**Constants** (`BrondleFly.cs:97-625`, prefab `BrondleFly`)
- Slime: from `(X + 7*dir, Y + 6)` (8 and 0 while hovering, +3 px and 0 while ducking). `vx = 180 * dir * (1.0..1.1) * (0.85..1.15) + 0.7*vx`, `vy = 25 + 0.5*max(vy, 0)`. With Down held, or hanging still for 0.2 s: `vx` x 0.17 and `vy` -4. Prefab life 0.55, damage 5, size 3, gravity 1800, +6 damage to units, ground damage 5 (2 on the second cell). Open-mouth sheet for 0.2 s.
- Hover: a second Jump press in the air, once per jump, 4 s. `vy` x 0.4 at the start, fall damped by `1 - 12t`, `vx` damped by `1 - 5t` without input. A press cancels it with `vy` +90. The end gives `vy` +40. Cells `(23 + FL % 6, 6)` at 0.033 s.
- Ceiling hang: grab a ceiling within 6 px while moving up or hovering. Left and Right move along it. Jump or Down lets go.
- Wall climb cells: `(12 + clamp(FL, 0, 4), 2)` and `(22 + clamp(FL, 0, 4), 2)` by hand, then `(16 + n, 2)` and `(26 + n, 2)`.
- Telefrag: direction from the eight-way input, else facing, 80 px. The best living enemy within (80, 80) and 50 degrees of that direction is the target. Without one: `find_open_spot`: up to 5 cells up, then up to 6 cells back toward the hero. An enemy within 32 px of the free spot becomes the target.
- A target dies (500 force both ways) and Seth takes its place with the bloody sheet. The sheet stays bloody until the bro changes.
- Ammo -1 only when the move is longer than 16 px on one axis. Cooldown 0.12 s. `vx` 0. Up held gives `vy` 120. Camera blends over 0.5 s.
- Melee: knife (add 38). It stops the hover.

**Steps**
- [ ] Write the failing tests:
  - `seth_brondle_telefrag_replaces_the_mook`: a Mook at +60 px dies, the hero stands at its position (tolerance 2), ammo -1, and `body_look` uses `EXTRA_BLOODY`.
  - `seth_brondle_short_teleport_costs_no_ammo`: with solid cells that leave only a free spot 16 px or less away, ammo stays 6 and the hero is outside solid cells. In the open, he moves 80 px and ammo is 5.
  - `seth_brondle_hovers_for_four_seconds`: a second Jump press holds him within 40 px of the start height for 3.5 s; `hovering` is false at 4.1 s. A third press ends it at once.
- [ ] Run `cargo test --locked seth_brondle_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['38']`. Update the `TeleFrag` assertion in `bro_projectiles_match_original_prefabs`.
- [ ] Implement the module. Delete the `TeleFrag` arm and the id 38 branches in `update.rs`. Correct the telefrag part of `authentic_special_mechanics_turkey_boomerang_telefrag_rc_buggy_and_bond`.
- [ ] Run `cargo test --locked seth_brondle_`. Expect 3 passed.
- [ ] Commit: `Bring Seth Brondle (id 38) to 1-to-1 original parity`.

### T7.4 (`heavy`): Bro Caesar (`id = 44`)

**Files**
- Create: `src/player/bros/bro_caesar.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/bros/bronan.rs`, `src/player/bros/brominator.rs` (visibility only), `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs` (`:1435`), `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BroCaesarState { wind_up: f32, fire_counter, spin: u32, spin_counter, recoil: f32, slam: SlamPhase, slam_frame, slam_counter, burst_time: f32 }`.
- `bronan.rs`: `SlamParams { ground_damage: i32, ground_radius: f32, launch: Vec2, blast_x: f32, air_waves: bool }` with `BRONAN_SLAM` and `CAESAR_SLAM`. `start_slam` and `tick_slam` get `&SlamParams` as their second argument. Bronan's numbers do not change.
- `tick_slam(ctx, &CAESAR_SLAM, caesar_burst)`: `caesar_burst(ctx: &mut BroCtx)` fires the minigun while `burst_time > 0`.
- Data row: `44: (None, "BroCeasar", 0, 0.0)`.

**Constants** (`BroCeasar.cs:47-490`, prefab `BroCeasar`)
- Wind-up: prefab `miniGunFireDelay` 0.35 s. Then one bullet per 0.033 s from `(X + 12*dir, Y + 6)` at `(400*dir, ±20)`. Prefab damage 2, life 0.3.
- Recoil: `m` grows from 1 to 12 at 6 per second. Push `-4 * m * dir`. In the air, lift `clamp(3*m, 3, 16)` per shot.
- Gun offset +2. Ducking adds 11 columns. Spin cells `7 + n % 2` while firing, `3 + n % 4` in the wind-up and wind-down.
- Special: `damage_ground` 20 radius 16, `vx = speed * dir`, `vy` 230, push 140. For 0.4 s the gun fires backward and down from `(X - 16*dir, Y + 10)` with `(-300*dir, -0.75*|vx|)`.
- Landing: `Giant` wave of range 144, facing side only, without air waves (`createAirWaves` false), ammo -1, `vy` 50, 0.4 s lock. Cells `(0..=8, 7)`.
- `specialProjectile` (`BroCeasar.cs:29`) and `CreateMinorGroundWave` (`:399`) are never used. No rocket exists. Name both in the module header.
- Melee: knife (add 44).

**Steps**
- [ ] Write the failing tests:
  - `bro_caesar_minigun_winds_up_first`: no bullet before 0.33 s of holding, at least 17 bullets by 1.0 s, damage 2, `vx` 400. In the air the hero falls more slowly while firing.
  - `bro_caesar_special_slams_without_rocket`: no bullet with `explode_range > 0` ever spawns, bullets during the leap have `vx < 0` and `vy < 0`, exactly one `Giant` wave appears on landing, ammo -1 on landing.
  - `bronan_slam_sends_one_giant_wave_forward` (T1.3) still passes unchanged.
- [ ] Run `cargo test --locked bro_caesar_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['44']`.
- [ ] Implement the module. Remove id 44 from the `DrunkRocketBarrage` arm. Brommando (1) still uses that arm. Correct item 44 of `late_roster_audit_parity_21_to_47`.
- [ ] Run `cargo test --locked bro_caesar_`. Expect 2 passed. Run `cargo test --locked bronan_`. Expect 3 passed. Run `cargo test --locked brommando`. Expect every Brommando test to pass.
- [ ] Commit: `Bring Bro Caesar (id 44) to 1-to-1 original parity`.

### T7.G (`gate`): P7 verification

**Files:** Modify `ROADMAP.md`, `README.md`.

- [ ] Run `make check && make build && make verify-level`. Expect exit code 0.
- [ ] Capture and inspect:
  ```bash
  for id in 22 27 38 44; do shot "p7-$id-fire" 4 BF_BRO=$id BF_AUTO_FIRE=1; done
  for id in 22 27 38 44; do shot "p7-$id-special" 1.35 BF_BRO=$id BF_AUTO_SPECIAL=1; shot "p7-$id-melee" 1.25 BF_BRO=$id BF_AUTO_MELEE=1; done
  shot p7-27-flight 1.8 BF_BRO=27 BF_AUTO_SPECIAL=1
  ```
  Expect 13 `OK` lines. Seth's fire frame shows the open-mouth sheet. Caesar's special frame shows no rocket.
- [ ] Repeat the id check of C6 against the P6 gate commit. Expect `['22', '27', '38', '44']`.
- [ ] Update the roster lines and the test count in `ROADMAP.md` and `README.md`.
- [ ] Commit: `Record P7 roster parity (22, 27, 38, 44)`.

---

### P8: Gadgets and tank

### T8.1 (`heavy`): Double Bro Seven (`id = 25`)

**Files**
- Create: `src/player/bros/double_bro_seven.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs` (`:947`, `:1940`), `src/doodads.rs`, `src/assets/mod.rs`, `src/vfx.rs`, `scripts/extract_bro_defs.py`
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `DoubleBroSevenState { gadget: Gadget, frame, counter, martinis: u8, fuel: f32, laser_angle: f32, laser_speed: f32, laser_target: Option<IVec2>, laser_repeat: u8, balaclava_time: f32, removing: bool, gun_frame, gun_counter }`.
- `Gadget { None, Martini, Jetpack, Laser, Balaclava, TearGas }` and `gadget_for_ammo(ammo: u8) -> Gadget`: 5 TearGas, 4 Martini, 3 Jetpack, 2 Laser, 1 Balaclava, else None.
- `ActiveSpecialBuffs::hides_player` adds `double_bro_seven.balaclava_time > 0.0`.
- `spawn_flame_wall(.., &LIFTOFF_WALL_SMALL, .., WallDir::Any)` for the jetpack.
- `MartiniShard` marker component, appended to `BroGrenadeQuery`: the glass breaks without damage.
- Data row unchanged: `MartiniGlass` 25/48. Extra sheet: `("00Bro7_Balaclava_anim", "bros/25_balaclava.rgba")`, `EXTRA_BALACLAVA = 0`.

**Constants** (`DoubleBroSeven.cs:78-640`, `DoubleBroSevenSpecialType.cs:1-10`, prefab `DoubleBroSeven`)
- Primary: `(X + 14*dir, Y + 9.5)`, 250*dir, `fireRate` 0.27, prefab damage 4, life 0.5.
- Martini (4 ammo): cells `(clamp(FL, 0, 10), 6)` at 0.0334 s, FL5 hold +0.25, FL10 throws the empty glass from `(X + 6*dir, Y + 10)` with `(100*dir, 110)`, ends FL11. Ammo -1. After more than 2 martinis the idle uses cells `(25 + FL % 7, 6)`.
- Jetpack (3 ammo): cells `(14 + clamp(FL, 0, 6), 7)`. FL5: `vy` 250 and a flame wall at `(X - 5*dir, Y + 9)`. Fuel 0.8 s: `vy += 200 * dt`, damped by `1 - 3t`. Ammo -1.
- Laser (2 ammo): cells `(clamp(FL, 0, 12), 7)`. From FL9: ammo -1, angle from 265 to 120 degrees (mirrored for left), speed 120 deg/s, +80 deg/s per second, in steps of 0.33 degrees. Ray 350 px from `(X + 4*dir, Y + 11)`: 5 damage, +2 for each repeated hit on the same cell or unit.
- Balaclava (1 ammo): cells `(26 + clamp(FL, 0, 5), 7)`. Then 5 s with the balaclava sheet. Mooks forget the hero. The end plays the cells backward. Ammo -1.
- Tear gas needs 5 ammo, and the prefab maximum is 4. Keep the branch: throw one generic `GrenadeTearGas` arc with ammo -1. Do not add another way to reach it.
- Death or a bro switch ends the gadget. Melee: punch.

**Steps**
- [ ] Write the failing tests:
  - `double_bro_seven_ammo_selects_the_gadget`: `gadget_for_ammo` for 5, 4, 3, 2, 1, 0; then four presses through real input run Martini, Jetpack, Laser, Balaclava in this order, and ammo ends at 0.
  - `double_bro_seven_laser_sweeps_through_a_wall`: with 2 ammo left, at least 3 wall cells in front lose hp, and a Mook at +80 px dies.
  - `double_bro_seven_balaclava_hides_him_for_five_seconds`: `hides_player()` is true at 4.5 s and false at 5.8 s; `body_look` uses `EXTRA_BALACLAVA`. The martini glass hurts nobody.
- [ ] Bring the ammo down through real special presses. Do not write `special_ammo` in a test.
- [ ] Run `cargo test --locked double_bro_seven_`. Expect red.
- [ ] Add the extra sheet and regenerate. Expect `changed ids: []`.
- [ ] Implement the module. Delete `bond_gadget`, the `SpyGadgets` arm and the `MartiniGlass` explosion branch. Correct the Bond part of `authentic_special_mechanics_turkey_boomerang_telefrag_rc_buggy_and_bond`.
- [ ] Run `cargo test --locked double_bro_seven_`. Expect 3 passed. Run `grep -rn "bond_gadget" src`. Expect no output.
- [ ] Commit: `Bring Double Bro Seven (id 25) to 1-to-1 original parity with four gadgets`.

### T8.2 (`heavy`): Burt Brommer (`id = 37`)

**Files**
- Create: `src/player/bros/burt_brommer.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/bros/brobocop.rs` (visibility only), `src/player/bros/macbrover.rs` (visibility only), `src/player/mod.rs`, `src/player/update.rs`, `src/player/weapons.rs`, `src/player/specials.rs` (`:2185`), `src/assets/mod.rs`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `BurtBrommerState { fire_delay, gun_frame, gun_counter, aiming: bool, aim_time: f32, special_cooldown: f32, reticle: Vec2, reticle_dir: Vec2, marks: Vec<Entity>, plant_cooldown: f32 }`.
- `BurtReticle` and `BurtMark { target: Entity }` components for the drawn markers. `run_frame` moves the reticle; it also despawns both kinds when `aiming` ends.
- `GuidedShot { targets: Vec<Entity>, speed: f32 }`, appended to `BroShotQuery`. It flies to each living target in order, then straight on. Take the steering from Brobocop's guided bullet.
- Marks use `StrikeHits.enemies`.
- `input_locked(37, ..)` is true while `aiming`.
- Data row: `37: ("specialSniperBulletPrefab", "BulletGuidedRobrocop", None, 0.0)`, damage 25.

**Constants** (`BroGummer.cs:47-335`, prefab `BroGummer`)
- Primary: `(X + 14*dir, Y + 8.5)`, 1200*dir, `vy` ±10, delay 0.3 s, push -110*dir, shake 0.2, gun frame 5. Prefab damage 6, life 0.2, 3 unit penetrations, 1 wall penetration.
- Special: ammo -1, cooldown 0.13 s, reticle starts at `(X, Y + 6.5)` moving in the facing direction at 125 px/s. The four direction keys steer it. The hero stands still, cell `(0, 9)`, gun frame 12. Every living Mook within 10 px of the reticle is marked once.
- Fire, Special, 5 s, or the hero's death fires one guided shot from `(X + 6*dir, Y + 11)` at 800 px/s, then 300 px/s steering speed, life 2 s, damage 25. Without marks it flies toward the reticle.
- Melee: on a living Mook within (8, 8) of `(X + 6*dir, Y + 6)`, or on a wall at `(X + 6*dir, Y + 10)`, plant one `SachelPackSticky` with velocity `(±10, 10)`: life 1 s, damage 25, range 20, cooldown 0.5 s. Else: punch.

**Steps**
- [ ] Write the failing tests:
  - `burt_fires_a_piercing_round_with_recoil`: `vx` 1200, damage 6, `pierce_left` 3, next shot no earlier than 0.3 s, hero `vx < 0` after the shot when facing right.
  - `burt_reticle_marks_and_the_guided_shot_kills`: Special, 0.6 s with no key: a Mook at +60 px is marked. Fire: the Mook dies within 1 s. The hero did not move. Ammo -1. Without any press the shot leaves at 5 s (tolerance 0.1).
  - `burt_plants_a_satchel_on_a_mook_else_punches`: a Mook at +8 px carries the satchel and dies after 1 s; with no Mook and no wall, no `SachelPackSticky` exists and `buffs.punch` is active.
- [ ] Run `cargo test --locked burt_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['37']`. Update the `RemoteSniper` assertion in `bro_projectiles_match_original_prefabs`.
- [ ] Implement the module. Delete the `RemoteSniper` arm and the id 37 branch in `update.rs`. Correct item 37 of `late_roster_audit_parity_21_to_47`.
- [ ] Run `cargo test --locked burt_`. Expect 3 passed. Run `cargo test --locked brobocop_ ; cargo test --locked macbrover`. Expect every test to pass.
- [ ] Commit: `Bring Burt Brommer (id 37) to 1-to-1 original parity`.

### T8.3 (`heavy`): Tank Bro (`id = 33`) and the pilotable tank

**Files**
- Create: `src/player/bros/tank_bro.rs`, `src/player/bros/tank_bro_tank.rs`
- Modify: `src/player/bros/mod.rs`, `src/player/bros/bronan.rs` (visibility only), `src/player/mod.rs`, `src/player/update.rs`, `src/player/weapons.rs`, `src/player/specials.rs` (`:1090`, `:1435`), `src/doodads.rs`, `src/main.rs`, `src/vfx.rs`, `src/assets/mod.rs`, `scripts/extract_bro_defs.py`, `src/assets/bro_defs.rs` (regenerated)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- `TankBroState { fire_delay, gun_frame, gun_counter, smash: SmashState, piloting: Option<Entity>, pilot_time: f32, drive: TankInput, eject: Option<f32> }`. `TankInput { move_x: f32, jump: bool, fire: bool, switch_gun: bool, leave: bool }`.
- `TANK_SMASH: SmashParams { uppercut_add: (50, 550), landing_half: (48, 12), wave_range: 128.0 }`. Calls `start_smash`, `tick_smash`, `smash_movement` and `smash_cell` (T1.3).
- `BazookaBlast { size: f32, tick: f32, hit: Vec<Entity> }`, spawned on the rocket's death and stepped by `update_tankbro_tank`.
- `TankBeacon` marker component, appended to `BroGrenadeQuery`. It replaces the five-rocket arm for this bro. Ids 3 and 47 keep it.
- `tank_bro_tank.rs`: `TankBroTank { vel: Vec2, facing: f32, hp: i32, shield_damage: i32, boost: BoostPhase, boost_hold: f32, fuel: f32, charges: u8, frame, counter, grounded: bool }`, child component `TankTurret { gun: TankGun, frame: i32, counter: f32, firing: bool, queued: bool, switching: bool }`, `TankGun { Shell, Cannon }`, `BoostPhase { None, WindUp, Boost }`, `TankShell` marker appended to `BroShotQuery`, system `update_tankbro_tank`, `spawn_call_in_tank(commands, grid, beacon: Vec2, facing: f32, sprites)`.
- `input_locked(33, ..)` is true while `piloting.is_some()`. `update_player` then copies the real input to `drive`, hides the hero and places him on the tank. While piloting, `update_enemy_bullets` (`src/doodads.rs:2241`) applies a hit to `TankBroTank` instead of the hero. A tank without a pilot takes hits too.
- Data row: `33: ("specialGrenade", "GrenadeAirstrike", None, None)`, damage 25, range 48, prefab `callInTank` 1. Extra sheets in this order: `("TANKBRO_TANK", "bros/33_tank.rgba")` `EXTRA_TANK = 0`, `("TankBroTank_Gun_Anim", "bros/33_tank_gun.rgba")` `EXTRA_TURRET = 1` (kind `Gun`).

**Constants: hero** (`TankBro.cs:28-311`, `RocketTankbro.cs`, `TankbroBazookaBlast.cs`)
- Rocket: `(X + 16*dir, Y + 13)`, 90*dir, delay 1.1 s, gun frame 5. Prefab life 0.6, damage 2.
- Blast: size 48 to 72 in steps of 8, one step per 0.1 s, damage 10, ground damage 15, half `(size, 0.55 * size)`, force (100, 210), shake 1.
- Melee: smash. A missed terrain hit is tried again 6 px higher.
- Special: throw the beacon (generic arc), ammo -1.

**Constants: call-in** (`GrenadeAirstrike.cs:65-125`)
- Snap the beacon to 16 px. Check 5 columns around it. Take the lowest spot with two neighbouring columns of equal height. The tank starts 200 px above the screen top, or at the side at `Y + 48` when a ceiling blocks the drop. The off-screen start must not despawn it: no left or top culling applies to the tank or its shells.

**Constants: tank** (`TankBroTank.cs:52-748`, prefab `TankBroTank`)
- Body cells 48 x 48, offset y 20. Health 150, `maxDamageBeforeExploding` 25, speed 60, jump force 290, 3 boost charges.
- **Enter:** Melee pressed while the hero is within 20 px in x and y of `(tank X, Y + 28)`. The hatch cell opens when the hero is within (24, 16). **Leave:** Melee pressed 0.2 s or more after entering. The hero appears at `Y + 32` with `vy` 130.
- Special while piloting switches the gun and costs no ammo (`:220-226`).
- Boost (`:67-89`, `:277-325`, `:653-665`): the hero's dash input starts the wind-up, if the tank has faced the same way for more than 0.2 s and a charge is left. The tank stands still. Wind-up cells `(FL, 2)` last 0.0334, 0.0667, 0.133, 0.133 and 0.25 s. If the direction key is released, the wind-up ends at no cost. Launch: one charge, `vy` 90, speed from 2 x to 3.5 x, fuel 1 s, the direction stays locked. Immune while boosting.
- Crush while driving: units 5 damage radius 10 at `(X + 8*dir, Y + 2)`, force `(vx, 40)`; ground 4 damage radius 11 at `(X + 10*dir, Y + 12)` and 1 damage at `Y + 21`. While boosting: units 25 damage radius 15; ground 15 damage radius 19 at `(X + 10*dir, Y + 20)`.
- Cells: idle `(0, 0)`, run `(FL % 3, 0)`; row 1: take-off `11 + n`, air 1..=7 by `vy`, landing `20 + n` with 0.0334 s and then 0.0667 s steps.
- Damage: hits add to `shield_damage`. Above 25 the tank shows the hurt look. A crush hit with more than 50 while a pilot is inside ejects him with `vy` 150 and destroys the tank. At 0 hp it explodes.

**Constants: turret** (`TankBroTankTurret.cs:57-360`, prefab)
- Cells `(frame, row)` of 48 x 48. The gun switch plays frames 0 to 20 (or back) at 0.0334 s.
- Shell: leaves at FL6 from `(X + 17*dir, Y + 33)` with `(135*dir, 135)`. Life 6 s, damage 10, range 36, gravity 600. FL4 holds +1 step, FL5 +2.
- Cannon: leaves at FL7 from `(X + 24*dir, Y + 22)` at 44*dir. Prefab `cannonFireSpeed` is **44**; the C# default and the spec say 80. The prefab wins. Rocket life 1 s, damage 15, range 56, acceleration 120, crushes 3 cells. FL3 holds +2 steps, FL4 +3, FL5 +4, FL6 +5.
- A press during the animation queues one more shot.

**Steps**
- [ ] Write the failing tests:
  - `tank_bro_rocket_leaves_a_growing_blast`: `vx` 90; next shot no earlier than 1.1 s; after the impact a Mook at 68 px is alive at 0.05 s and dead at 0.4 s.
  - `tank_bro_beacon_drops_the_tank_on_flat_ground`: ammo 1 to 0; one `TankBroTank` lands within 5 columns of the beacon, not inside solid cells; no `BombardmentRocket` spawns.
  - `tank_bro_enters_drives_fires_and_leaves`: Melee next to the tank sets `piloting`; Right for 1 s moves the tank 40..=80 px and the hero with it; Fire spawns one `TankShell` with velocity (135, 135); Special, then Fire spawns a rocket with `vx` 44; Melee again clears `piloting`, and the hero has `vy` 130 above the tank.
  - `tank_bro_tank_stays_after_its_owner_dies`: the pilotless tank still exists 1 s after the death; a switch to another bro removes it.
- [ ] Run `cargo test --locked tank_bro_`. Expect red.
- [ ] Edit data and regenerate. Expect `changed ids: ['33']`.
- [ ] Implement `tank_bro.rs` first and get the first test green. Then implement `tank_bro_tank.rs` and add `update_tankbro_tank` to the end of the bro-entity group in `src/main.rs` and `bro_app`.
- [ ] Remove id 33 from every placeholder branch and from `DrunkRocketBarrage`. Brommando (1) keeps the arm.
- [ ] Run `cargo test --locked tank_bro_`. Expect 4 passed. Run `cargo test --locked bronan_`. Expect 3 passed. Run `cargo test --locked brodell_ ; cargo test --locked trent_broser_`. Expect every test to pass.
- [ ] Commit: `Bring Tank Bro (id 33) to 1-to-1 original parity with a pilotable tank`.

### T8.4 (`heavy`): Shared cleanup and last placeholders

**Files**
- Modify: `src/player/mod.rs`, `src/player/update.rs`, `src/player/specials.rs`, `src/player/weapons.rs`, `scripts/extract_bro_defs.py` (comments only)
- Test: `src/player/tests/bros.rs`

**Interfaces**
- No new production name. If a stray entity shows up, fix the owner's system: it despawns its entities when `env.owner_is(id)` is false.

**Steps**
- [ ] Write the tests:
  - `bro_switch_during_action_leaves_no_stray_entity_or_lock`: for every id in 17..=47, start (a) the special and (b) the melee in a fresh `bro_app(id)`, run 0.3 s, switch to Rambro (0) through `ActiveBroDef`, run 0.2 s. Then `ActiveSpecialBuffs` has the default of every nested state, `input_locked(0, ..)` is false, `hides_player()` is false, and none of these components exists: `BroveheartSword`, `ElectricZap`, `FlameWallExplosion`, `BandMember`, `RevivedAlly`, `BrodatorTargeting`, `MatildaTarget`, `RemoteControlCar`, `BurtReticle`, `BurtMark`, `TankBroTank`.
  - `bro_switch_while_piloting_the_tank_frees_the_hero`: enter the tank, switch, then Right moves the new hero.
  - `clear_modes_resets_late_roster_state`: assert that the test covers all 30 state fields and `punch`, `van_damme_kick`.
  - `teleports_never_end_in_solid_cells`: for ids 24, 29, 30, 34 and 38, run the dash or teleport against a wall 1, 2, 4 and 6 cells thick. The hero's feet box never overlaps a solid cell afterwards.
- [ ] Run `cargo test --locked bro_switch_ ; cargo test --locked clear_modes_ ; cargo test --locked teleports_never_`. Each failure names the bro to fix. Expect 2, 1 and 1 passed at the end.
- [ ] List what is left of the placeholders: `grep -nE "def\.id == (1[7-9]|[234][0-9])|\| ?(1[7-9]|[234][0-9]) ?(\||=>|\))" src/player/update.rs src/player/specials.rs src/player/weapons.rs`. Every hit must be a hook call, `uses_knife` or a roster table. Delete the others.
- [ ] Delete `BroSpecialKind` variants without a user: `cargo clippy --all-targets -- -D warnings` names them. `KatanaDash` (6) and `DrunkRocketBarrage` (1) stay.
- [ ] Read `late_roster_audit_parity_21_to_47`. Delete each remaining item that a `<bro>_` test covers. If nothing is left, delete the test.
- [ ] Run `git diff $(git merge-base HEAD origin/master) -- src/player/tests | grep '^-.*fn '`. Expect only names that this plan deletes: `toll_broad_fires_six_scattered_pellets`, and `late_roster_audit_parity_21_to_47` if it became empty.
- [ ] Run `make check`. Expect exit code 0.
- [ ] Commit: `Clean up late roster state and remove the last placeholder specials`.

### T8.G (`gate`): Final verification

**Files:** Modify `ROADMAP.md`, `README.md`.

- [ ] Run `make check && make build && make verify-level`. Expect exit code 0.
- [ ] Capture and inspect P8:
  ```bash
  for id in 25; do shot "p8-$id-fire" 4 BF_BRO=$id BF_AUTO_FIRE=1; done
  for id in 37 33; do shot "p8-$id-fire" 1.65 BF_BRO=$id BF_AUTO_FIRE=tap; done
  for id in 25 37 33; do shot "p8-$id-special" 1.35 BF_BRO=$id BF_AUTO_SPECIAL=1; shot "p8-$id-melee" 1.25 BF_BRO=$id BF_AUTO_MELEE=1; done
  shot p8-33-tank 5 BF_BRO=33 BF_AUTO_SPECIAL=1
  ```
  Expect 10 `OK` lines. The tank frame shows the body and turret sheets on the ground, not clipped.
- [ ] Play the tank once by hand with `BF_BRO=33 ./target/release/broforce-rs`: call it, enter, drive, fire both guns, leave. No environment hook covers this chain. If nobody can play, say in the report that only the e2e test covers it.
- [ ] Capture one frame for every id as a last regression check:
  ```bash
  for id in $(seq 0 47); do shot "all-$id" 4 BF_BRO=$id BF_AUTO_FIRE=1; done
  ```
  Expect 48 `OK` lines and no log line that is missing from `/tmp/bro-parity/baseline.log`.
- [ ] Repeat the id check of C6 against `origin/master`. Expect every id from 17 to 47 except 23, 25, 32, 35, 46 and 47, whose rows do not change, and no id below 17.
- [ ] Mark the roster complete in `ROADMAP.md`. Update the test count and the roster text in `README.md`.
- [ ] Commit: `Record P8 roster parity (25, 33, 37) and complete the 48-bro roster`.
