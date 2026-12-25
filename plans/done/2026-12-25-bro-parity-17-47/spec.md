# Fullsend: 1-to-1 Bro Parity for Remaining Roster (17..=47)

**Date:** 2026-12-25
**Scope:** /Users/sand/MyFiles/Projects/MyProjects/broforce-rs
**Status:** approved

## TL;DR

**P1 — Blades and shockwaves: Bronan (17), Broheart (28), Brolander (31), Xebro (35)**
- **What:** real sword state machines, ground shockwaves, thrown Claymore, returning Chakram. Repairs the broken sprite generator first.
- **Why:** the four share one short-lived invisible bullet, and `make extract-assets` crashes today.
- **You decide:** nothing.
- **Does NOT:** change bros 0..=16.

**P2 — `BrocSnipes` family: TheBrode (24), Broden (30), BroLee (34), Broctor Death (45)**
- **What:** directional sword combos, impale dash, five-point palm, chained kicks, branching lightning.
- **Why:** four different specials share one `KatanaDash`.
- **You decide:** nothing.
- **Does NOT:** refactor Brade (6), which already has parity.

**P3 — Flame, shotgun and band: Ripbro (18), BroMax (23), Desperabro (40), Toll Broad (46)**
- **What:** real flame walls, dragon-breath shotgun, boomerang catch, mariachi serenade with two band companions.
- **Why:** specials are delayed explosions, and Desperabro fires 5 pellets at 360 px/s instead of 4 at 240/264.
- **You decide:** nothing.
- **Does NOT:** add playable versions of the band members.

**P4 — Burst, time and magnum: Time Bro (19), Broniversal (20), Dirty Brory (32), Trent Broser (47)**
- **What:** exact bursts, time boost, revive blast with allies, 1.6 s magnum reload.
- **Why:** burst counts, reload time and special durations are wrong.
- **You decide:** nothing.
- **Does NOT:** give Dirty Brory a baseball bat. The original has that code but never runs it.

**P5 — Grenade launchers: Broddock (21), Demolition Bro (36), Broney Ross (41), Bronnar Jensen (43)**
- **What:** cooked grenades, manual bomb detonation, staggered sticky grenades, drivable RC car.
- **Why:** launch arcs, fuses and detonation rules are invented.
- **You decide:** nothing.
- **Does NOT:** change the finished grenades of bros 0..=16.

**P6 — Throwers and stealth: Brodator (26), Brofessional (29), Broffy (39), Lee Broxmas (42)**
- **What:** charged spear, radar and shoulder cannon, teleport stab, stake and holy water, sequential knives.
- **Why:** charge, stealth, targeting and teleport are missing or approximate.
- **You decide:** nothing.
- **Does NOT:** reuse Brochete's steerable spray for Lee Broxmas. The original spray has a fixed angle.

**P7 — Aerial and slam: Cherry (22), Brocketeer (27), Seth Brondle (38), Bro Caesar (44)**
- **What:** downward-fire hover, jetpack dive, fly hover with 8-way telefrag, minigun leap-slam.
- **Why:** flight is approximate, and Bro Caesar fires rockets that the original never fires.
- **You decide:** nothing.
- **Does NOT:** change Brominator's (10) minigun.

**P8 — Gadgets and heavy: Double Bro Seven (25), Tank Bro (33), Burt Brommer (37)**
- **What:** ammo-selected spy gadgets, a guided multi-target sniper shot, and a pilotable tank called in by grenade.
- **Why:** Tank Bro fires a rocket barrage instead of calling his tank. This is the largest single item in the feature.
- **You decide:** nothing.
- **Does NOT:** make other mechs or vehicles pilotable.

## Problem(s)

C# citations are `File.cs:line` under the gitignored `assets/local/decompiled/`. "Prefab" means a serialized value read with UnityPy from `/Applications/Broforce.app` on 2026-12-25. Each of the 31 classes has exactly one hero prefab, so its values are unambiguous.

1. **Thirty-one bros have no parity module.** `src/player/bros/mod.rs:1-19` registers modules for ids 0..=16 only. Ids 17..=47 run on per-id branches in `src/player/update.rs:1413-1488` and `src/player/update.rs:1519-1551`. `ROADMAP.md:36` lists the range as open.

2. **The sprite and stats generator is broken.** `scripts/extract_bro_defs.py:441` reads `A.BRO_SHEETS`, and `scripts/extract_bro_defs.py:73` parses the same table for names. Commit `0215985` deleted that table from `scripts/extract_broforce_assets.py`. The script now stops with `AttributeError`, so `make extract-assets` cannot regenerate `bro_defs.rs`.

3. **C# defaults are not the shipped values.** Prefabs override class fields on 18 of the 31 bros. Lee Broxmas has `knifeSprayCount = 12` in `LeeBroxmas.cs:18`, but his prefab ships 4. Code ported from C# alone would be wrong, as `src/player/specials.rs:1759-1762` already is.

4. **Special data is invented.** `CUSTOM_SPECIAL_REFS` (`scripts/extract_bro_defs.py:333-374`) contains made-up names and numbers for most of these bros, such as `"FlurryKick", 15, 42.0` for BroLee. The values flow into `src/assets/bro_defs.rs`. They are not evidence of parity.

5. **Unrelated specials share one approximation.** `KatanaDash` serves ids 24, 30, 34 and 45 (`src/player/specials.rs:1603-1678`). `FlameWall` serves 18 and 29 with timed explosions (`src/player/specials.rs:1811-1835`). `DrunkRocketBarrage` serves 33 and 44 (`src/player/specials.rs:58`), and neither original bro fires it.

6. **Primary weapons are wrong.** Brofessional shoots at 340 px/s and Tank Bro at 280 (`src/player/update.rs:1536`, `src/player/update.rs:1539`). The originals use 250 (`TheBrofessional.cs:40`) and 90 (`TankBro.cs:38-40`). Six melee bros fire a generic bullet (`src/player/update.rs:1469-1488`) instead of running a sword or kick state machine.

7. **Melee is one shared slash.** Ids 17..=47 fall through to the generic slash at `src/player/update.rs:277-282`. The original selects among 16 melee types from a serialized `meleeType` (`BroBase.cs:727-760`).

8. **Existing tests lock in placeholders.** `late_roster_audit_parity_21_to_47` (`src/player/tests/bros.rs:256`) and `toll_broad_fires_six_scattered_pellets` (`src/player/tests/mod.rs:284`) assert the approximations. They will fail when the code becomes correct.

9. **Alternate sprite sheets are missing.** The extractor's alternate-sheet branch covers only ids 10, 13, 25 and 26 (`scripts/extract_bro_defs.py:377-398`). `PlayerSprites` has one `alt_body`, one `alt_gun` and one `alt_special` slot (`src/assets/mod.rs:341-352`). Desperabro alone needs five extra sheets.

## Goals

1. Give each id in 17..=47 a dedicated module that matches the original primary, special, melee, passives and sprites. (Problems 1, 5, 6, 7)
2. Restore the generator, and prove that it reproduces the committed files before any data changes. (Problem 2)
3. Take every number from the effective source: prefab value first, C# literal second. (Problems 3, 4)
4. Remove the shared approximations and invented constants for these ids. (Problems 4, 5)
5. Replace placeholder assertions with 2-3 headless e2e tests per bro. (Problem 8)
6. Extract every alternate sheet that these bros show on screen. (Problem 9)
7. Keep bros 0..=16 unchanged in behaviour.

## Non-goals

- Do not refactor finished modules for ids 0..=16. Widening an id gate or the visibility of a function is allowed.
- Do not build a generic weapon, melee or special framework.
- Do not port code that the original never runs. The rule is in "Effective behaviour" below.
- Do not change Bevy, Rust or any crate version.
- Do not tune balance or feel away from the original.

## Roster Parity Architecture & Shared Mechanics

### Effective behaviour: which source wins

| Order | Source | Example |
| --- | --- | --- |
| 1 | Live runtime value, when static sources disagree (`AGENTS.md`, "Analyzing the Original") | Position after `Start` |
| 2 | Prefab field | Dirty Brory `reloadDelayDuration = 1.6` |
| 3 | C# literal inside a method | Tank Bro rocket speed 90 (`TankBro.cs:38-40`) |
| 4 | C# field default, only when the field is not serialized | - |

A method counts only if the shipped game can reach it. Three known traps:

- **Dirty Brory's bat.** `DirtyHarry.cs:107-204` overrides the custom melee. His prefab `meleeType` is `Punch`, and no code reassigns it. `BroBase.cs:740-743` therefore runs the punch.
- **Tank Bro's barrage.** `firingBarage` is read at `TankBro.cs:70` and only ever set to false at `TankBro.cs:86`.
- **Bro Caesar's rocket.** `BroCeasar.cs:29` declares `specialProjectile`. No method uses it.

### Prefab overrides that change the port

| Id | Field: C# default -> prefab |
| --- | --- |
| 17 | `groundSwordDamage` 3 -> 5; `enemySwordDamage` 5 -> 0 (`Blade.cs:24-26`) |
| 20 | `serumDuration` 2 -> 6.5; `serumSpeed` 130 -> 135; `extraFireDelay` 0.24 -> 0.30; kick force 350/110 -> 330/150 (`BroniversalSoldier.cs:12-60`) |
| 21 | launch 250/60 -> 200/95 (`ColJamesBrodock.cs:8-10`) |
| 22 | air diagonals (±280, -240) -> (±160, -330); `hoverSinStart` 4.8 -> 3.0; `hoverSinForce` 0.15 -> 0.12; `defaultHoverForce` 0.25 -> 0.20 (`CherryBroling.cs:9-27`) |
| 23 | `boomerangSpeed` 200 -> 240 (`BroMax.cs:7`) |
| 25 | laser 120->30 degrees becomes 265->120; `laserAngleSpeed` 90 -> 120; `forceSpecialType` LaserWristWatch -> None (`DoubleBroSeven.cs:19-63`) |
| 26 | `stealthModeDuration` 20 -> 4; `glitchFrameRate` 0.2 -> 0.025 (`Predabro.cs:27`, `Predabro.cs:73`) |
| 27 | `hoverDuration` 1.5 -> 2.2; `hoverSinSpeed` 5 -> 12; `hoverSinStart` 4.8 -> 20; `hoverSinForce` 0.15 -> 0.08; `defaultHoverForce` 0.25 -> 0.09; `airdashFadeRate` 0.0667 -> 0.0333 (`TheBrocketeer.cs:7-35`) |
| 28 | `groundSwordDamage` 10; `enemySwordDamage` 8 (no C# default, `BroveHeart.cs:23-25`) |
| 29 | `maxTeleportHoldFrames` 20 -> 30 (`TheBrofessional.cs:22`) |
| 30 | `upperCutAnimationRow` 7 -> 8; `lightningRange` 50 -> 60; `chainLightningRange` 40 -> 50; zapper offset (-16, -12) -> (-12, -8) (`Broden.cs:35-53`) |
| 31 | `groundSwordDamage` 3 -> 5; `enemySwordDamage` 5 -> 4 (`Blade.cs:24-26`) |
| 32 | `reloadDelayDuration` 1.0 -> 1.6 (`DirtyHarry.cs:7`) |
| 35 | sword damage 4 ground / 5 enemy; knock 120/150; `flipJumpYI` 100 -> 160; `flipGravityM` 1 -> 0.7; `wallInFrontAttackDistance` 19 -> 24 (`Xebro.cs:8-44`) |
| 40 | `bulletSpeed` 400 -> 240 (`Desperabro.cs:16`) |
| 42 | `knifeSpraySpeed` 520 -> 420; `knifeSprayCount` 12 -> 4 (`LeeBroxmas.cs:16-18`) |
| 43 | launch 300/60 -> 240/75 (`BronnarJensen.cs:12-14`) |
| 44 | `miniGunFireDelay` 1.25 -> 0.35 (`BroCeasar.cs:7`) |

Projectile prefabs override defaults too. Bronan's and Brolander's `BulletShockWave` ships `maxPenetrations = 3`, not 9 (`BulletShockWave.cs:6`). Each phase repeats this check for every projectile and effect prefab that it ports.

### Per-bro targets

"Now" is the current placeholder in `src/player/`. Speeds are px/s.

| Id | Primary | Special | Melee (effective) |
| --- | --- | --- | --- |
| **P1** 17 Bronan | Hold-to-charge swing; wave speed 250 × 1/3, 2/3 or 1; damage bonus 0..30 (`BronanTheBrobarian.cs:434-466`) | Leap, then one-direction shockwave of range 144 on landing (`:123-143`, `:268-297`) | Smash: alternating uppercut; airborne smash blast (`:477-516`, `:573-654`) |
| 28 Broheart | 48x48 Claymore, no projectile (`BroveHeart.cs:205-229`, `:460-572`) | FREEDOM panic aura, 6.7 s (`:401-456`) | Throws the sword, then fights with fists until pickup (`:84-113`, `:699-800`) |
| 31 Brolander | Sword with a shockwave on frame 4 (`TheBrolander.cs:473-526`) | Quickening zaps (`:345-444`); ammo starts at 0, +1 per 5 kills, max 5; resurrects at 2+ ammo (`:207-227`, `:557-607`) | Punch override (`:691-731`) |
| 35 Xebro | Sword reach 32; Fire + direction starts a flip attack (`Xebro.cs:147-212`, `:497-666`) | Chakram thrown diagonally down; ammo returns on catch (`:465-494`) | Punch; `Custom` while the Chakram is out (`:162`, `:487-492`) |
| **P2** 45 Broctor Death | Neutral and four-way combo slashes, bullet deflection (`BrocSnipes.cs:70-112`, `:190-411`) | 0.5 s impale dash at 240 with chimney flip (`:424-483`, `:806-822`) | Knife |
| 24 TheBrode | `BrocSnipes` combo | Five-point palm: 300 lunge, 3 damage; miss gives a 1.5 s delay (`TheBrode.cs:27-160`) | Throws a 250 px/s knife (`:196-254`) |
| 34 BroLee | Fast kick combo with float pause (`BroLee.cs:28-143`, `:497-512`) | Up to 15 chained auto-target hits (`:365-389`, `:829-1002`) | Four-way air dash; Knife when no dash is available (`:864-896`) |
| 30 Broden | 4 branching electric shocks per press (`Broden.cs:73-93`, `:441-465`) | 0.5 s dash with explosive end, then a backward spin (`:130-216`, `:379-401`) | Uppercut; double-tap Down teleports (`:219-331`, `:500-558`) |
| **P3** 46 Toll Broad | Close blast, projectile clearing, 4 flame pellets and 1 main pellet (`TollBroad.cs:13-52`). Now: 300 px/s cone | `GrenadeCluster`, 3 waves | Knife |
| 23 BroMax | Inherits Toll Broad (`BroMax.cs:3`). Now: 5-pellet cone | 240 px/s boomerang; ammo returns on catch (`BroMax.cs:21-67`) | Punch |
| 40 Desperabro | 4 pellets at 240/264, vy ±75/±25, alternating hands, delays 0.4/0.05 (`Desperabro.cs:246-285`). Now: 5 at 360 | 4.2 s serenade, two companions, musical shockwave (`:161-176`, `:301-321`, `:509-663`) | Knife overrides and slide roll (`:345-404`, `:428-489`) |
| 18 Ripbro | 700 px/s plasma (`EllenRipbro.cs:22`) | Directional `FlameWallExplosion` on frame 3 (`:27-104`) | Knife |
| **P4** 19 Time Bro | 6-round burst, then 0.4 s (`TimeBroVanDamme.cs:61-75`). Now: 3 rounds | Time boost; hero runs on unscaled time (`:26-31`, `:134-150`) | VanDammeKick |
| 20 Broniversal | 3-round burst, 420 px/s (`BroniversalSoldier.cs:110-117`, `:291-293`) | `ReviveBlast` and 6.5 s serum; death grace with self-revive (`:139-218`, `:425-442`) | VanDammeKick, stronger in frenzy (`:543-550`) |
| 47 Trent Broser | 800 px/s, y ±30 (`TrentBroser.cs:11-17`) | `GrenadeAirstrike` | Knife |
| 32 Dirty Brory | 750 px/s, 6 shots, 1.6 s staged reload (`DirtyHarry.cs:25-105`). Now: 0.90 s | `GrenadeMolotov` | Punch |
| **P5** 21 Broddock | Cooked grenade, launch 200/95 (`ColJamesBrodock.cs:98-184`) | `GrenadeCluster` on the same arc (`:43-58`) | ChuckKick (`NorrisBro.cs:9-67`) |
| 36 Demolition Bro | Bomb at 100/100; second press detonates (`DemolitionBro.cs:19-64`). Now: 165/115 | Freeze grenade (prefab `FlashBang`) | Knife |
| 43 Bronnar Jensen | Sticky grenade 240/75, `fireDelay` 0.6 (`BronnarJensen.cs:78-107`) | Drivable RC car (`:35-50`, `:111-163`) | Knife |
| 41 Broney Ross | Alternating dual pistols, 450 px/s (`BroneyRoss.cs:20-74`) | 3 staggered sticky grenades 115/105, 160/130, 200/155 (`:94-158`). Now: thrown together at 160..260 | Knife |
| **P6** 42 Lee Broxmas | 3 sequential knives at 270 (`LeeBroxmas.cs:55-88`). Now: 3 at once | Fixed-angle spray at 420: 5 passes × 3 = 15 knives (`:115-173`, `:318-351`) | Knife |
| 39 Broffy | 400 px/s stake on `gunFrame == 3` (`Broffy.cs:7-36`) | Holy water 200/150 (`:174-188`) | Knife override: silent stake, dashing kick (`:46-117`) |
| 26 Brodator | Spear on release: 400, or 664 when charged 0.5 s (`Predabro.cs:141-190`). Now: 560 at 0.45 s | 4 s stealth, radar pulse, lock-on cannon (`:246-604`); self-destruct on death (`:628-683`) | Knife |
| 29 Brofessional | 250 px/s silenced pistol (`TheBrofessional.cs:40`). Now: 340 | `MatildaTargettingWave` (`:52-107`) | Teleport stab (`:130-264`, `:307-450`) |
| **P7** 22 Cherry | Fires down in the air and hovers (`CherryBroling.cs:5-17`, `:230-296`) | `rocketGrenade` with somersault (`:390-426`) | Knife-kick with bounce (`:436-556`) |
| 27 Brocketeer | Rambro gun; 2.2 s jetpack hover (`TheBrocketeer.cs:118-236`). Now: 1.5 s | Diagonal dive with dash blast (`:322-456`, `:560-587`) | JetpackPunch (`BroBase.cs:972`) |
| 38 Seth Brondle | Synced slime spit; 4 s hover; ceiling hang (`BrondleFly.cs:50-163`, `:477-562`) | 8-way 80 px telefrag (`:245-365`) | Knife |
| 44 Bro Caesar | Minigun with 0.35 s wind-up (`BroCeasar.cs:189-372`) | Leap with auto-fire, then shockwave slam (`:63-125`, `:376-396`). Now: rockets | Knife |
| **P8** 25 Double Bro Seven | 250 px/s (`DoubleBroSeven.cs:86`). Now: 320 | Gadget chosen by remaining ammo (`:363-372`) | Punch |
| 37 Burt Brommer | 1200 px/s, `extraFireDelay` 0.3 (`BroGummer.cs:133-139`). Now: 1100 at 0.78 s | 5 s reticle, then a guided shot through marked targets (`:53-98`, `:194-276`) | Plants a `SachelPack` (`:297-331`) |
| 33 Tank Bro | 90 px/s rocket, `fireDelay` 1.1 (`TankBro.cs:38-40`). Now: 280 at 0.95 s | Grenade calls in a pilotable tank (`GrenadeAirstrike.cs:26-28`, `:65-125`) | Smash (`TankBro.cs:97-311`) |

Double Bro Seven's gadget follows the ammo count (`DoubleBroSevenSpecialType.cs:1-10`): 4 = Martini, 3 = Jetpack, 2 = Laser, 1 = Balaclava. Tear gas needs 5 ammo, and his prefab maximum is 4. Keep the tear-gas branch, but do not make it reachable in another way.

### Shared heritage

| Mechanic | Used by | Decision |
| --- | --- | --- |
| `BrocSnipes` combo and impale dash | 45 (base), 24, 34 | One module `broc_snipes.rs`, taking a small per-bro table of frames, boxes and damage. Broden (30) derives from `BroBase`, so he has his own dash. |
| `Brochete` | none of 17..=47 | **Correction to the brief:** `LeeBroxmas.cs:4` extends `BroBase`. The class is a near copy with a fixed spray angle. Reuse machete projectile stepping from `bros/brochete.rs`, not `tick_machete_spray`. |
| `BulletShockWave` | 17, 31 | One projectile step: 3 penetrations, damage -1 per hit, colour fade (`BulletShockWave.cs:28-58`). |
| `ExplosionGroundWave` | 17, 44 | One entity and system in `ground_wave.rs`. Bronan needs it for the swing and the slam, Bro Caesar for the slam. |
| `GrenadeCluster` | 21, 46 | Extend the existing arm at `src/player/specials.rs:1029`. Both prefabs use 3 waves, 0.2 s apart. Toll Broad's children are `GrenadeMolotovFire`; Broddock's are `GrenadeSmall`. |
| `FlameShotgunProjectile` | 23, 46 | One `fire_dragon_breath` in `toll_broad.rs`, called by both. Keep the `SetDamage` order quirk at `TollBroad.cs:41-45`: pellet 3 keeps its prefab damage. |
| `FlameWallExplosion` | 18, 25, 27, 29 | One stepped entity in `flame_wall.rs`, with prefab columns, rate and damage flags as parameters. |
| `ElectricZap` | 30, 31 | One beam entity in `electric_zap.rs`. |
| Smash melee | 17, 33 | `TankBro.cs:97-311` mirrors Bronan. P1 writes it; P8 calls it. |
| Knife melee | 18, 26, 34, 36, 38, 39, 40..=47 | Reuse `rambro::start_knife_melee` (`src/player/bros/rambro.rs:436`), which already ports `BroBase` Knife. Widen the id gate. 39 and 40 keep their overrides. |
| Punch melee | 23, 25, 31, 32, 35, 37 | New `punch.rs` from `BroBase.cs:870-1152`. JetpackPunch (27) adds only its movement. |
| VanDammeKick | 19, 20 | New `van_damme_kick.rs` from `VanDammeBro.cs:7-150`. |
| Existing modules | 21, 47 -> `brodell.rs`; 37 -> `brobocop.rs`, `macbrover.rs`; 41 -> `brohard.rs`; 44 -> `brominator.rs`; 40 -> `boondock.rs` pattern | Call or widen. Do not copy. |

### State ownership

`ActiveSpecialBuffs` (`src/player/mod.rs:154-378`) holds flat, prefixed fields, and `clear_modes()` resets each by hand (`src/player/mod.rs:381-528`). Thirty-one more bros would make a missed reset likely.

New bros use one nested state struct each:

```rust
// src/player/bros/bronan.rs
#[derive(Default)]
pub struct BronanState { /* charge, slam and melee fields only */ }

// src/player/mod.rs, in ActiveSpecialBuffs
pub bronan: bros::bronan::BronanState,

// src/player/mod.rs, in clear_modes()
self.bronan = Default::default();
```

- A state whose cleared value is not zero implements `Default` by hand. Example: 6 loaded rounds for Dirty Brory.
- The phase that ports a bro deletes its old flat fields, such as `bronan_charging` (`src/player/mod.rs:290`). It first confirms that no other code reads them.
- Fields of bros 0..=16 stay flat.

### Bevy systems and the 16-parameter limit

- `update_player` takes 9 parameters (`src/player/update.rs:25-46`). Per-bro code runs through function calls that receive `PlayerFeedback` (`src/player/mod.rs:743-763`). Add no parameter to `update_player`.
- `update_special_buffs` is close to the limit (`src/player/specials.rs:335-350`). Add no per-bro logic there.
- A new system exists only for an entity that outlives the player's frame. Each takes one new `BroEntityEnv` `SystemParam`, modelled on `BoondockEnv` (`src/player/bros/boondock.rs:367-377`).

| System | Phase | Entities |
| --- | --- | --- |
| `update_ground_waves` | P1 | `ExplosionGroundWave` |
| `update_broveheart_sword` | P1 | Thrown Claymore |
| `update_electric_zaps` | P1 | `ElectricZap` beams |
| `update_flame_walls` | P3 | `FlameWallExplosion`, `MatildaTargettingWave` |
| `update_desperabro_band` | P3 | Campa and Quino |
| `update_revived_allies` | P4 | Revived units |
| `update_brodator_targeting` | P6 | Radar, locks, shoulder cannon |
| `update_tankbro_tank` | P8 | Pilotable tank |

These run as one new `.chain()` group in `src/main.rs`, after the enemy and projectile group (`src/main.rs:147-162`) and before the group that applies explosions. Their damage messages then resolve in the same frame.

```
player group -> enemies/projectiles -> NEW bro entities -> life/explosions/terrain -> triggers -> vfx
```

Bros with their own special timing bypass `execute_special_release`, as Brochete does (`src/player/update.rs:1741-1766`). The bypass becomes one `match def.id` that returns whether the special was handled.

### Pilotable tank (Tank Bro)

The special prefab is `Grenade Summon Tank` with `callInTank = 1`. The tank drops from 200 px above the screen onto the lowest flat spot near the grenade (`GrenadeAirstrike.cs:65-125`).

| Part | Behaviour |
| --- | --- |
| Entry and exit | The hero enters and leaves through the hatch; the driver sprite shows in the turret (`TankBroTank.cs:185-218`) |
| Movement | Prefab speed 60, jump force 290; dash boosts up to 3.5× speed and uses fuel (`TankBroTank.cs:436-500`, `:653-665`) |
| Guns | Special switches between two guns (`TankBroTank.cs:220-226`); big rocket at 80 px/s, shells at 150/150 (`TankBroTankTurret.cs:33`, `:342`, `:351`) |
| Crushing | Damages ground and units in the direction of travel (`TankBroTank.cs:713-748`) |
| Damage | Immune while boosting. Past the 25-damage limit with a pilot inside, crush damage above 50 ejects the pilot and destroys the tank (`TankBroTank.cs:111-133`). Prefab health is 150. |

While piloting, `update_player` skips hero movement and weapons, and the tank system reads `PlayerInput`.

### Asset extraction policy

1. **Repair first.** Restore `BRO_SHEETS` in `scripts/extract_broforce_assets.py` from `0215985^`. Both `scripts/extract_bro_defs.py:73` and `:441` read it from that file.
2. **Prove it.** Run the generator and `cargo fmt`. `git diff` on `bro_defs.rs` and `bro_intros.rs` must be empty. This was tested on a scratch copy: the unpatched script fails, and the patched one reproduces both files exactly.
3. **Then change data.** Each phase replaces its `CUSTOM_SPECIAL_REFS` rows with the real class name and prefab numbers. If a special has no prefab, damage and range are 0, and the constants live in the bro module with a C# citation.
4. **Extra sheets** use prefab `pixelDimensions`, never estimates. `PlayerSprites` gains one `extra: Vec<Handle<Image>>` field. Each bro module owns named indices into it. The three `alt_*` slots stay for bros that use them.
5. Never commit `assets/local/`. Never edit generated Rust files by hand.

| Id | Extra sheets (source texture names, all present in the bundle) |
| --- | --- |
| 20 | `Broniversal Soldier Gun Disarmed Anim` |
| 21 | `Col James Broddock gun_anim_cooking` |
| 25 | `00Bro7_Balaclava_anim` |
| 26 | `PredabroShoulderCannon`, `Predabro Search Ring`, `Predabro_anim glitch 2`, `PredabroTarget`, `PredabroSymbols` |
| 28 | `BROVEHEART_gun_anim_disarmed` |
| 33 | `TANKBRO_TANK`, `TankBroTank_Gun_Anim` |
| 38 | `BrondleFly_anim Bloody`, `BrondleFly_anim_mouth`, `BrondleFly_anim_mouth Bloody`, `BrondleFly_mouth_anim`, `BrondleFly_teleport In` |
| 39 | `BroffyHalo`, `Viscera` |
| 40 | `Desperabro_guitar_anim`, `DesperabroSpecial1_anim`, `DesperabroSpecial1_guitar_anim`, `DesperabroSpecial2_anim`, `DesperabroSpecial2_guitar_anim` |
| Melee with a hidden gun | The bro's `disarmedGunMaterial` texture |

Projectile and effect sheets, such as `flame_blue` and `Plasma Bullet Beam`, are added by the phase that draws them.

## File-level changes

| File | Change |
| --- | --- |
| `scripts/extract_broforce_assets.py` | Restore `BRO_SHEETS` (P1). Add shared effect textures as phases need them. |
| `scripts/extract_bro_defs.py` | Correct the `CUSTOM_SPECIAL_REFS` rows for 17..=45. Extract the extra sheets listed above. |
| `src/assets/bro_defs.rs`, `src/assets/bro_intros.rs` | Regenerated only. `bro_intros.rs` should not change. |
| `src/assets/mod.rs` | Add `PlayerSprites.extra` and load it per id. |
| `src/player/bros/mod.rs` | Register the new modules. Define `BroEntityEnv`. |
| `src/player/bros/{bronan,broheart,brolander,xebro}.rs` | New P1 modules. |
| `src/player/bros/{ground_wave,electric_zap,punch}.rs` | New shared P1 mechanics, each with at least two users. |
| `src/player/bros/{broc_snipes,the_brode,bro_lee,broden}.rs` | New P2 modules. `broc_snipes.rs` is Broctor Death and the family core. |
| `src/player/bros/{toll_broad,bro_max,desperabro,ripbro,flame_wall}.rs` | New P3 modules. |
| `src/player/bros/{time_bro,broniversal,trent_broser,dirty_brory,van_damme_kick}.rs` | New P4 modules. |
| `src/player/bros/{broddock,demolition_bro,bronnar_jensen,broney_ross}.rs` | New P5 modules. |
| `src/player/bros/{lee_broxmas,broffy,brodator,brofessional}.rs` | New P6 modules. |
| `src/player/bros/{cherry,brocketeer,seth_brondle,bro_caesar}.rs` | New P7 modules. |
| `src/player/bros/{double_bro_seven,burt_brommer,tank_bro,tank_bro_tank}.rs` | New P8 modules. |
| `src/player/bros/{rambro,brodell,brohard,brominator,brobocop,macbrover,brochete}.rs` | Widen visibility or id gates for reuse. No behaviour change for their own bros. |
| `src/player/mod.rs` | Add one nested state per bro. Reset it in `clear_modes()`. Delete replaced flat fields. |
| `src/player/update.rs` | Dispatch primary, melee, movement and frames to the modules. Delete the placeholder branches for ported ids. |
| `src/player/specials.rs` | Route each special to its module. Delete `KatanaDash`, `FlameWall` and other arms once their last user is ported. |
| `src/player/weapons.rs` | Step the new projectile classes. Remove `toll_broad_pellets` (`src/player/weapons.rs:59`) in P3. |
| `src/main.rs` | Add the bro-entity system group. |
| `src/doodads.rs` | Add the Mook reactions that these bros need: dance, revive as ally, panic aura. |
| `src/vfx.rs`, `src/audio.rs` | Add only the effects and sounds that a ported bro emits. |
| `src/player/tests/bros.rs`, `src/player/tests/mod.rs` | Add tests per bro. Correct placeholder assertions in the same phase. |
| `ROADMAP.md`, `README.md` | Check off bros and update the test count after each phase. |
| `docs/bro-parity-guide.md`, `lessons/03-bro-parity-vfx-and-bevy-patterns.md` | Record the prefab-over-C# rule and the reachability rule (P1). |

## Tests

### Headless e2e tests, per bro

Each bro gets 2-3 tests in `src/player/tests/bros.rs`. They drive real systems through `PlayerInput`, not injected state. Together they cover:

1. **Primary:** muzzle position, velocity, damage, count and cadence over simulated time.
2. **Special:** trigger frame, ammo use, main effect, end condition.
3. **Melee or passive:** hit frame, damage, movement, and Fire-to-cancel where the original allows it.

### Tests for the riskiest rules

| Phase | Must be proven |
| --- | --- |
| P1 | Three charge levels give three wave speeds. Brolander starts at 0 ammo and resurrects only at 2 or more. A caught Chakram returns its ammo. |
| P2 | Each of the four directions gives its own hit box. A missed palm applies the 1.5 s delay. BroLee stops at 15 hits. |
| P3 | Desperabro fires exactly 4 pellets at 240/264. Toll Broad's third pellet keeps prefab damage. |
| P4 | Time Bro fires 6 rounds per burst. Dirty Brory reloads in 1.6 s and punches. The serum lasts 6.5 s. |
| P5 | Cooking shortens the fuse. The second press detonates Demolition Bro's bomb. The RC car explodes when its owner dies. |
| P6 | The knife spray throws 15 knives. The spear changes prefab at 0.5 s. A teleport blocked by terrain does not pass through. |
| P7 | Hover lasts 2.2 s for Brocketeer. A telefrag that moves 16 px or less costs no ammo. Bro Caesar spawns no rocket. |
| P8 | Ammo 4, 3, 2, 1 select Martini, Jetpack, Laser, Balaclava. The hero can enter, drive, fire and leave the tank. |

### Shared tests

- `clear_modes()` returns every new bro state to its default.
- Switching bros during a special, a melee and a pilot state leaves no stray entity or lock.
- All tests for ids 0..=16 pass without edits. Exception: an assertion inside a mixed test that targets an id in 17..=47.
- Placeholder assertions are corrected in the phase that ports the bro. Each correction cites the C# line or prefab field in the test. Known cases: `src/player/tests/bros.rs:4`, `:256`, `:1102`, `:1206`, and `src/player/tests/mod.rs:59`, `:146`, `:284`.

### Generator check

After each regeneration, `git diff` on generated files shows only rows for that phase's ids.

### Live verification, per bro

Build the release binary. Capture at least one primary frame and one special frame. Add a melee, flight or companion frame when the bro has one.

```
BF_BRO=<id> BF_AUTO_FIRE=1    BF_SCREENSHOT=<png> BF_SHOT_DELAY=<s> ./target/release/broforce-rs
BF_BRO=<id> BF_AUTO_SPECIAL=1 BF_SCREENSHOT=<png> BF_SHOT_DELAY=<s> ./target/release/broforce-rs
```

- The app keeps running after the capture. Wait for the PNG, then stop the process.
- Inspect each frame: correct sheet, correct row, sprite not clipped, no z-fighting.
- Check stdout and stderr for panics, warnings and missing assets.
- Use `BF_KILL_AT` for death behaviour (20, 26, 31, 43).
- Compare with the original through `unity-inspector` when static sources leave a visual question open.

## Failure modes & decisions

| Failure | Behaviour |
| --- | --- |
| C# default and prefab disagree | Use the prefab. Cite both in the module header. |
| Static sources and runtime disagree | Use runtime. Record the finding in `docs/` or `lessons/`. |
| Original code exists but is unreachable | Do not port it. Name it in the module header so that nobody "fixes" it later. |
| Regeneration changes unrelated rows | Stop the phase. Find the cause before accepting the diff. |
| A git worktree has no `assets/local/` | Link it to the main checkout's directory before running tests. `all_48_bros_have_authentic_specials_and_extracted_sprites` returns early without assets (`src/player/tests/bros.rs:1174`), so a green run would prove nothing. |
| An extra sheet is missing at runtime | Load it as optional and draw the base sheet. The asset test still fails, so the gap is visible. |
| Hero dies or switches during a special | `clear_modes()` resets state. Owned entities despawn, or detonate where the original does (43). |
| Hero dies while a companion or tank exists | Follow the original class. The tank stays without a pilot. |
| No valid target (26, 37) | Brodator gets his ammo back (`Predabro.cs:239-241`). Burt's reticle follows `BroGummer.cs:194-276`. |
| Teleport or dash target is inside terrain (24, 29, 30, 34, 38) | Use the original's own block limits. Never leave the hero inside a solid cell. |
| Two entities despawn and read each other in one frame | Use a flag set in the same system. Deferred `Commands` are not visible until the next sync point. |
| A system reaches 16 parameters | Group parameters in a `SystemParam`. Do not split the behaviour across systems. |
| Projectile spawns off screen | Exempt it from left and top culling, as the Brodell airstrike already is. |
| Original uses `Random` | Use the existing seeded generators. Tests assert ranges and counts, not exact samples. |
| An effect targets other players (19, 20, 28) | Apply it to the local hero only. Co-op is a separate roadmap item (`ROADMAP.md:41`). |
| A phase gate fails | Fix it before the next phase starts. Do not weaken an assertion to pass. |

## Out of scope

- Local or online co-op, including boosts to other heroes.
- Campaigns, biomes, bosses and enemies that the current levels do not contain.
- Pilotable Mook mechs, and any vehicle other than Tank Bro's tank and Bronnar Jensen's car.
- `GrenadeAirstrike` mech call-in (`callInMech`). No prefab in this roster enables it.
- Restructuring `update.rs`, `specials.rs` or `ActiveSpecialBuffs` beyond the lines that ported bros replace.
- Bros outside the 48-entry roster.

## Rollout

All work lands on `feat/bro-parity-17-47`, branched from `master`, with one commit per task. One independent review covers the whole branch after P8.

- **P1** — Generator repair, then Bronan (17), Broheart (28), Brolander (31), Xebro (35); ends with green `make check && make build && make verify-level`.
- **P2** — Broctor Death (45), TheBrode (24), BroLee (34), Broden (30); ends with green `make check && make build && make verify-level`.
- **P3** — Toll Broad (46), BroMax (23), Desperabro (40), Ripbro (18); ends with green `make check && make build && make verify-level`.
- **P4** — Time Bro (19), Broniversal (20), Trent Broser (47), Dirty Brory (32); ends with green `make check && make build && make verify-level`.
- **P5** — Broddock (21), Demolition Bro (36), Bronnar Jensen (43), Broney Ross (41); ends with green `make check && make build && make verify-level`.
- **P6** — Lee Broxmas (42), Broffy (39), Brodator (26), Brofessional (29); ends with green `make check && make build && make verify-level`.
- **P7** — Cherry (22), Brocketeer (27), Seth Brondle (38), Bro Caesar (44); ends with green `make check && make build && make verify-level`.
- **P8** — Double Bro Seven (25), Burt Brommer (37), Tank Bro (33); ends with green `make check && make build && make verify-level`.

## As-built notes

Deviations and runtime findings reconciled against `Assembly-CSharp.dll` and serialized Unity prefabs during execution:

- **Plan table C11 deviations (all accepted from decompiled C# + prefabs):**
  - `disarmedGunMaterial`: drawn only by Broheart (28) (`BroveHeart.cs:90`); extracted-only for Broniversal Soldier (20) (`20_gun_disarmed.rgba`); omitted for other bros since `BroBase.cs:857` hides the gun object during melee.
  - `Viscera` (`39_viscera.rgba`): extracted-only for Broffy (39) since only `Brochete.cs:447` renders viscera.
  - Brolander (31): fires no ground shockwave because `TheBrolander.RunGun` overrides the only method that emits one.
  - Bronan (17): single uppercut row (`punchCount` is never written in C#).
  - Tank Bro (33) tank: prefab `cannonFireSpeed = 44` (overriding C# default / spec 80); shell launch velocity `(135*dir, 135)` (overriding 150/150); enter/exit via `Melee`, gun toggle via `Special`.
  - Shared legacy branches retained for early roster only: `KatanaDash` kept for Brade (6), `DrunkRocketBarrage` kept for Brommando (1), `burst_left`/`burst_timer` kept for Brobocop (11); all late-roster IDs removed.
  - `bro_projectiles_match_original_prefabs` assertions updated for ids `24, 33, 36, 37, 38, 39, 43` where legacy assertions checked placeholder classes or wrong gravity.
- **Additional implementation & gate findings:**
  - `T4.3` (Trent Broser, 47) promoted from `light` to `heavy` because it writes production code, and id `47` was added to `alt_special` (`special/7.rgba`) in `src/assets/mod.rs` so bombardment rockets render with the missile sprite.
  - `BroneyRoss` (41), `LeeBroxmas` (42), and `BroCeasar` (44) gun-sheet column shifts (`+9`, `+12`, `+11`) correspond to one-armed ladder/zipline hanging in C#; regular ducking uses standard `TestVanDammeAnim` frames.
  - `MatildaTargettingWave` (`ExplosionTargettingWave` Unity material) has `_TintColor.a = 0.08235` (2× shader effective alpha `0.165`), applied in `src/vfx.rs` during `T6.G` after inspecting `p6-29-special.png`.
  - `MapController.DamageGround` (`MapController.cs:88`) calls `Physics.OverlapSphere(..., range * 0.5f)`. Added `damage_ground_range` in `src/player/bros/mod.rs` after the Opus 5.6 branch review and converted all 13 late-roster ground-damage call sites (plus removed Brodator's duplicate full-radius `Explosion` terrain carve on self-destruct).
  - Bottomless-chasm deaths (`feet_y < -TILE * 3.0`) bypass `bros::intercept_death` and clear active modes (`b.clear_modes()`), and `TankBroTank` chasm eject triggers at `-TILE * 2.5` (`-40 px`) before the hero's `-48 px` death floor.
  - Manual interactive Tank Bro playtest (`T8.G`) could not be driven by a human during autonomous `/fullsend`; covered by headless e2e tests (`tank_bro_enters_drives_fires_and_leaves`, `tank_bro_beacon_drops_the_tank_on_flat_ground`, `tank_bro_tank_stays_after_its_owner_dies`, `bro_switch_while_piloting_the_tank_frees_the_hero`) and visually verified live capture `p8-33-tank.png`.
