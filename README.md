# broforce-rs

**Broforce rebuilt from scratch in Rust + Bevy `0.20.1` for Apple Silicon.**

Blow holes through jungle cliffs, city blocks, burning forests, volcanic Hell plateaus, and purple Alien hives. Collapse wooden bridges in domino chains, ride steel ziplines & elevators, hijack jetpack enemy **MookMechs**, and battle the full campaign boss roster — **Terrorcopter**, **Alien Sandworm**, **Mammoth Tank**, **Mammoth Kopter**, **GR666 Swiss Army Tank**, **Alien Queen**, **Alien Heart**, **Satan True Form**, **Mega Satan**, and **Goliath Mech** — across **sixty-two full campaign missions** and **5 biomes** with **Truck, Helicopter drop-off, and Hell Portal intros** and all **48 playable bros**, running natively on Metal.

Every sprite, prefab, sound effect, and binary mission map extracts locally from your own copy of `/Applications/Broforce.app` into gitignored `assets/local/` (OpenMW model). No original game files live in this repository.

## Quick Start

Requires macOS (Apple Silicon), Rust (`1.100.0` via `rust-toolchain.toml`), `uv`, and a local install of `/Applications/Broforce.app`.

```bash
make extract-assets  # pull sprites, 561 WAV clips, and WM_Intro missions into assets/local/
make run             # build release and launch ./target/release/broforce-rs
```

Jump straight to any mission or bro from the terminal:

```bash
BF_LEVEL=1 BF_BRO=8 ./target/release/broforce-rs   # Bridge Ambush as Bro in Black
```

## What's Playable Today

### Sixty-Two Campaign Missions Across 5 Biomes (`WM_Intro`..`WM_Hell`)

Parsed directly from the original binary `Campaign` and `MapData` files, with **Mission 1 (`Level1a`) verified byte-for-byte** against `/Applications/Broforce.app`:

| # | Mission | Slug (`BF_LEVEL`) | Highlights |
|---|---|---|---|
| 1 | **Jungle Insertion** | `0` / `level1a` | Opening truck drop, bridge assault, fortress climb, rooftop Satan finale |
| 2 | **Burning Bridge** | `1` / `level1` | Scripted `Area` trigger ignites and collapses the main bridge in real time |
| 3 | **Highland Ambush** | `2` / `level2b` | Vertical `96×128` tower climb, suicide bombers, parachute reinforcements |
| 4 | **Fortress Summit** | `3` / `level2` | Underground bunker, propane rockets, `MookBigGuy` minigunners & `MookDog`s |
| 5 | **Outpost Assault** | `4` / `level3b` | `256×64` jungle push, `MookDoor` reinforcement bunkers, `MookTruck` & a beehive |
| 6 | **Bomber Valley** | `5` / `level_suicide` | Dense suicide-bomber & oil-barrel chain-reaction gauntlet |
| 7 | **Convoy Run** | `6` / `level_trucks` | `MineFieldSign` + `LandMine` terraces & 4 armored `MookTruck` convoys |
| 8 | **Terrorcopter Boss** | `7` / `level_kopterboss` | Multi-stage **Terrorcopter (`Mookopter`)** gunship boss fight & crash finale |
| 9 | **Dog Kennels** | `8` / `level_dogs` | 30 leaping `MookDog`s, 7 landmines, and 3 `MookDoor` bunkers |
| 10 | **Propane Gauntlet** | `9` / `level_propane` | Suicide bombers, `MookBigGuy` patrols & chain-detonating propane tanks |
| 11 | **Scout & Tank** | `10` / `level_scout` | Scouts who raise the alarm, `MookTruck`, and armored **Rocket Tank** |
| 12 | **Mook Launcher** | `11` / `level_mooklauncher` | Rideable steel **Ziplines** & the **Terrorkannon**, a tank that throws suicide bombers |
| 13 | **City Assault** | `12` / `level_city1` | **City** skyline parallax, `CityBrick`/`CityRoad`/`MetalBridge`/`MetalLadder`, ziplines, a lift, cars, barbed wire, windows to break & pipelines that burn down in a chain, villagers to arm & captives to free, an execution & a bombing of two houses as scripted scenes |
| 14 | **Burning Jungle** | `13` / `level_burning1` | **BurningJungle** fiery sky & charred palms, shimmering heat & embers, bombardment triggers |
| 15 | **Gates of Hell** | `14` / `level_hell1` | **Hell** volcanic sky & a ride into the level on a **Zipline** of guts, ruins with cathedral windows, hills of crumbling skulls, statues, small cages with prisoners, stone ladders, torches, smoke & shimmering heat, pools of blood, captives on crosses with seagulls on top, skinless mooks, undead, hell dogs, bombers, a warlock & boomers |
| 16 | **Alien Hive** | `15` / `level_alien1` | **Forest + Alien Hive**: `AlienEarth` that bleeds green slime, 40 eggs that open next to the hero, Xenomorphs, Facehuggers, Melters that roll at him & Brute, hidden nests and ambushes |
| 17 | **Hell Portal** | `16` / `level_hell_portal` | **Hell Portal** intro (`HeroLevelEnterPortal`), demonic ruins, pools of blood, lost souls, soul catchers & a brute with walls of flame, skull turrets that rise out of the ground, a bone worm mini-boss, cages & Satan finale |
| 18 | **Sandworm Boss** | `17` / `level_sandworm` | Segmented terrain-carving **Alien Sandworm** boss fight (`180 HP`) & alarm tower |
| 19 | **Mech & Mammoth** | `18` / `level_mammoth` | Pilotable jetpack **MookMechs**, alarm towers & **Mammoth Tank** boss (`220 HP`) |
| 20 | **Turret Fortress** | `19` / `level_turrets` | Rideable **Elevators**, sliding **`WallOfGuns`** bunker turrets, saw blades that roll away when shot off & alarm tower |
| 21 | **Sky Fortress Boss** | `20` / `level_skyfortress` | Twin-rotor **Mammoth Kopter** gunship boss (`260 HP`) over the floating Sky Fortress |
| 22 | **Alien Queen Boss** | `21` / `level_alienqueen` | **Alien Queen (`AlienSlugBoss`)** (`280 HP`), Phase-2 damaged form, acid & Xenomorph eggs, bones that shoot out of the floor, the ceiling & the wall |
| 23 | **Satan True Form** | `22` / `level_beefysatan` | **Beefy Satan** on his hill (`300 HP` in each of his two forms): leaps that smash the ground, fans of fire, a force field with a bombardment, a second form in flames with four worms, and a run to the exit from the field that eats the level |
| 24 | **Mega Satan Final** | `23` / `level_megasatan` | Towering multi-part **Mega Satan** final boss (`420 HP`), sweeping third-eye lasers & `Rain of Fire`, two pigs to ride on |
| 25 | **Goliath Terrorbot** | `24` / `level_goliath` | Fortress summit showdown against the armored **Goliath Mech** (`300 HP`) |
| 26 | **Grenadier Intro** | `25` / `level_grenadier` | Hong Kong Mission 2 (`WM_City1(mouse)[1]`): `195×92` City push introducing **MookGrenadiers**, the terrain-digging **`MookDumpTruck`** (`MookVehicleDigger`), and the mounted **`MookGunplacement`** chaingun turret |
| 27 | **City Demo** | `26` / `level_city_demo` | Hong Kong Mission 3 (`WM_City1(mouse)[2]`): `232×44` City gauntlet with washing-line ziplines, sewer slime webs & water drips, Rocket Tank & MotorBikes, `MookGunplacement`, and cooking **`Doodad Small Crate 3 Explosives`** ammo crates |
| 28 | **City Ziplines** | `27` / `level_city_ziplines` | Hong Kong Mission 4 (`WM_City1(mouse)[3]`): `212×118` vertical City rooftop descent with long ziplines, `MusicType.Silence` opening into `BossPulseType.Mech` ominous music & `Burning` sky shift, 2 pilotable **MookMechs**, and 3 `MookGunplacement` turrets |
| 29 | **Drill Bombardment** | `28` / `level_drills_bombardment` | India Mission 2 (`WM_Bombardment(mouse)[1]`): `189×44` Burning Jungle gauntlet with 4 emerging **DrillCarriers**, 3 pilotable **MookMechs**, 3 `MookDoor` bunkers, heat haze & embers, and 10 bombardment/paradrop zones |
| 30 | **Seoul Ziplines** | `29` / `level_korea_ziplines` | South Korea Mission 1 (`WM_City2(mouse)[0]`): `185×88` DampCave City rooftop & sewer zipline gauntlet with `Preset_DampCave City` grading & backdrops, washing-line & telephone-pole ziplines, elevator shaft, blimp & motorbike, alarm tower, 3 tied captives, and `CheckTerrain` trigger |
| 31 | **Big Suicide Intro** | `30` / `level_big_suicide` | South Korea Mission 2 (`WM_City2(mouse)[1]`): `252×51` DampCave City push introducing 25 HP **MookSuicideBig** heavy bombers (`60 px` blast, `explodeOnLand`), `Urban BathroomBGTile` & Desert earth/brick backwalls, `FadeOutMusic`/`FadeInMusic` bombardment ambush, `MookDumpTruck`, `MookGunplacement`, blimp, motorbike & sewage pools |
| 32 | **Grenadier Pit** | `31` / `level_grenadier_pit` | South Korea Mission 3 (`WM_City2(mouse)[2]`): `47×180` vertical DampCave City pit descent with `Helicopter` drop-off intro, 12 **MookGrenadiers**, 3 **MookSuicideBig** bruisers, 2 pilotable **MookMechs**, 25 spike pits, 12 minefields, rolling boulders & bottom Satan summit |
| 33 | **Quiet City** | `32` / `level_quiet_city` | South Korea Mission 4 (`WM_City2(mouse)[3]`): `160×88` DampCave City rooftop & sewer gauntlet with silent opening, scripted `Scout` ambush, 6 zipline pairs, 4 tied captives, 2 **MookSuicideBig** bruisers, `FadeOutMusic` + `Ambience::City` shift, and silent `FadeToBlack` walk-off finale (completing South Korea 5/5) |
| 34 | **Short Bunker** | `33` / `level_short_bunker` | Ukraine Mission 1 (`WM_KazakhstanRainy(mouse)[0]`): `117×75` Forest bunker climb transitioning from `Day` (`Chernobyl`) to `Overcast` + `Drizzle` rain, with 2 `WallOfGuns` turrets (including reversed var 9), 2 `MookDoor`s, a `MookTruck`, zipline, 3 scouts & summit Satan |
| 35 | **Bunker Islands** | `34` / `level_bunker_islands` | Ukraine Mission 2 (`WM_KazakhstanRainy(mouse)[1]`): `146×147` Forest island bunker chain with 6 linked ziplines, a pilotable **MookMech**, 2 `WallOfGuns` bunkers, Rocket Tank, bouncy tyre, 4 rescue cages & suicide-bomber ambushes (completing Ukraine 4/4) |
| 36 | **Panama Start** | `35` / `level_panama_start` | Panama Mission 1 (`WM_AlienMission1(mouse)[0]`): `179×76` Jungle village with thatch huts, 2 Jungle villagers, 2 pigs, 3 crucifixes (2 live `Torture DoodadCrucifix` + 1 skeleton), `Overcast` + `Drizzle` rain shift & `"Zoom Crucifix"` Satan cutscene |
| 37 | **Panama Prelude** | `36` / `level_panama_prelude` | Panama Mission 2 (`WM_AlienMission1(mouse)[1]`): `205×41` Overcast rainy Jungle battlefield aftermath with 35 `QuietDeath` corpses, Vault ruins, 21 boulders, 10 alien worms, `FadeOutMusic`, and `CallHelicopter` extraction trigger |
| 38 | **Panama Aliens at End** | `37` / `level_panama_aliens` | Panama Mission 3 (`WM_AlienMission1(mouse)[2]`): `256×74` rainy Jungle push with 2 unfolding **`MookArtilleryTruck`**s firing arcing `HeavyShell` volleys, 3 `QuietDeath` Jungle villagers, 2 crucifixes, `"Carnage Scene"` Xenomorph ambush, `"Alien Rise"` cave-climbing aliens & Satan finale |
| 39 | **Panama Facehuggers** | `38` / `level_panama_facehuggers` | Panama Mission 4 (`WM_AlienMission1(mouse)[3]`): `256×33` stormy Jungle crawl introducing 17 Facehuggers, 10 Xenomorphs, 12 rolling boulders, collapsing alien caves, `QuietDeath` villagers, and an `"End Level"` `SpawnResource` Xenomorph ambush |
| 40 | **Panama Cliff Chase** | `39` / `level_panama_cliff` | Panama Mission 5 (`WM_AlienMission1(mouse)[4]`): `193×53` Jungle hive & cliff chase with 13 Facehuggers, 13 Xenomorphs, 8 Alien Eggs, 11 rolling boulders, alarm tower, `BossPulseType.Soldier` (`Dolph`) creepy music cue & Satan finale (completing Panama 6/6) |
| 41 | **Congo Cave Elevator** | `40` / `level_congo_elevator` | Congo Mission 1 (`WM_AlienMission2(mouse)[0]`): `175×53` rainy Jungle entry descending by 18-rail **`GiantElevator`** into a dripping cave with 32 Alien Eggs, 31 boulders, multi-entity `MusicCave` (`VictimMook`) trigger, `MusicType.Alien` track & Satan exit elevator |
| 42 | **Congo Cave Deeper** | `41` / `level_congo_deeper` | Congo Mission 2 (`WM_AlienMission2(mouse)[1]`): `195×32` `DampCave` underground crawl with Truck intro, `AlienEarth`, 16 Alien Eggs, 23 `TrapAlien` bone traps (vertical & shaft), 60 boulders, cobwebs, slime drips & Satan perched on the exit `GiantElevator` |
| 43 | **Congo Back To Back** | `42` / `level_congo_backtoback` | Congo Mission 3 (`WM_AlienMission2(mouse)[2]`): `156×32` `DampCave` hive arena with `SpawnPoint(1)` start, 28 Xenomorphs (`Alien Swarm` chained path/wait/face/alert ambush), `AlienLadder` (`FG 39`), 2 `AlienCage`s, `AlienGiantSandWorm` & `GiantElevator` abyss exit |
| 44 | **Congo Brute & Spikes** | `43` / `level_congo_brute` | Congo Mission 4 (`WM_AlienMission2(mouse)[3]`): `184×32` `DampCave` gauntlet with `SpawnPoint(1)` start, 87 `TrapAlien` bone traps, 26 boulders, 2 `AlienCage`s, scripted `AlienBrute` charge, bloom shift & `GiantElevator` abyss exit (completing Congo 5/5) |
| 45 | **Amazon Alien Invasion** | `44` / `level_amazon_alien0` | Amazon Mission 1 (`WM_AlienMission4(mouse)[0]`): `197×37` Forest & hive assault with 6 `QuietDeath` `"DeadMook"` corpses, `AlienSpawn` melter waves, `QuickTriggerAliens` (`vars 1/6/7/8`), 6 ziplines, `Drizzle` weather shift, alarm tower & Satan finale |
| 46 | **Amazon Mosquitoes** | `45` / `level_amazon_mosquitoes` | Amazon Mission 3 (`WM_AlienMission4(mouse)[2]`): `189×37` Forest/cave push with `GoDown` `GiantElevator` entry, 12 hovering `AlienMosquito`s, `AlienGiantSandWorm`s, bridge collapse + Facehugger/Melter `AlienSpawn` waves, bombardments & `BackgroundPiecesAlien` |
| 47 | **Amazon Holdout** | `46` / `level_amazon_survival` | Amazon Mission 4 (`WM_AlienMission4(mouse)[3]`): `188×35` hive trek with `GoDown` `GiantElevator` entry, `Elevator(0)`, 4 `AlienDoor` mosquito hives, `BackgroundPiecesAlien` (`HideTerrain`), `Silence` music fade, and 30 s `%timer SECONDS LEFT` survival holdout ending in `CallHelicopter` extraction |
| 48 | **Heart of the Hive** | `47` / `level_amazon_boss` | Amazon Mission 5 (`WM_AlienMission4(mouse)[4]`): `172×32` Helicopter drop-off boss gauntlet with upward/downward `AlienMosquitoHive`s & telescoping `AlienMouthDoor` concertina jaws (`AlienTurrets`), 6 `AlienDoor`s, 91 `TrapAlien` bone spikes, `CutsceneHeart` (`114`), `AlienCreepy`/`AlienBoss` music, and the towering **`AlienHeartBoss`** (`BossSlugHeart` + 10 `GunStack`s + articulated `WormLeg`s; completing Amazon 5/5) |
| 49 | **Portal Intro** | `48` / `level_hell_portal_intro` | Hell Mission 1 (`WM_Hell[0]`): `206×80` Helicopter drop-off into Hell with `AmbienceType.Hell`, paired `BackgroundChain` chains, foreground `HellFog`, `Silence` + `"Dog zoom"` scripted `HellDog` ambush & explosion finale |
| 50 | **Hell Ziplines** | `49` / `level_hell_intro_zip` | Hell Mission 2 (`WM_Hell[1]`): `243×99` Hell canyon ziplines with swaying wall manacles, blood pools with skulls, scripted `UndeadBomber` & twin `Warlock` scenes & explosion finale |
| 51 | **Tomb of unf Zip** | `50` / `level_hell_tomb` | Hell Mission 4 (`WM_Hell[3]`): `256×62` catacomb push with spinning `SawBlades Hell` traps, 5 `UndeadBomber` charge ambushes, `SatanChant` music, **`Intro_Boss_Executioner` (`118`)** cutscene & twin Executioner altar |
| 52 | **Hell Temple** | `51` / `level_hell_temple` | Hell Mission 5 (`WM_Hell[4]`): `229×38` temple gauntlet with 20 **`HellCrushingWall`** crushers (`Trap(6)`), 3 chained **`Hell Chandelier 1`**s (`Boulder(4)`), 4 burning **`Brazier`**s, and the blood-fed **`Blood Altar`** (`Switch(1)`) summoning `WarlockPortal`s |
| 53 | **Trench of Souls** | `52` / `level_hell_trench` | Hell Mission 6 (`WM_Hell[5]`): `187×76` Hell spike trench with 44 sword traps, hanging corpse cages, **`Intro_Boss_Satan` (`120`)** Business Satan cutscene, `DamageUnit` + `CallHellPortal` exit sequence & Warlock ambush |
| 54 | **Satan Taunt** | `53` / `level_hell_satan_taunt` | Hell Mission 7 (`WM_Hell[6]`): `216×73` Hell Portal entry with `QuickTriggerHell` Satan/undead ambushes (`Satan.FadeInMysteriously`), 10 `HellCrushingWall`s, `CheckPointAirdrop`, `"Camera Trap"` `WarlockPortalLarge` Boomers, vertical fireballs & `CallHellPortal` exit |
| 55 | **Deep Throat** | `54` / `level_hell_deep_throat` | Hell Mission 9 (`WM_Hell[8]`): `146×109` vertical descent with 43 `LostSoul`s, 2 `SoulTurret`s, 24 `HellCrushingWall`s, 83 spikes & twin `Blood Altar`s (including `WarlockPortalLarge` Boomers) |
| 56 | **Gates of Souls** | `55` / `level_hell_gates` | Hell Mission 10 (`WM_Hell[9]`): `200×88` Hell stronghold with twin `Blood Altar`s, 11 `LostSoul`s, 6 `HellBoomer`s, 5 `Warlock`s, 37 spikes, carved Hell boulder & Satan finale |
| 57 | **Worm Trap** | `56` / `level_hell_worm_trap` | Hell Mission 11 (`WM_Hell[10]`): `217×90` catacomb push with parachuted `AmmoCrate` airdrops (`(55, 7)`), `BossPulseType.Hell` (`Satan`) pulse music, twin **`BoneWorm`** + **`BoneWorm Behind`** arena (`Activate`/`Deactivate`) & `TriggerKind::Variable` (`WormDeath >= 2 -> CallHellPortal`) |
| 58 | **Satan Run** | `57` / `level_hell_satan_run` | Hell Mission 13 (`WM_Hell[12]`): `241×44` sprint ahead of the devouring crimson **`ForceFieldHell`** across 64 Hell boulders, `HellChase` music, fake extraction helicopter shot down by **`BossLaserBeam`** (`CallLaserBeam(21)` + `SatanLaugh(30)`), and `SetImmuneToOutOfBounds` drop straight into Mega Satan (completing **America / Hell 14/14**!) |
| 59 | **Bombardment Run** | `58` / `level_ng_bombardment` | New Guinea Mission 1 (`WM_Bombardment2(mouse)[0]`): `335×86` Burning Jungle truck insertion across 19 bombardment/paradrop zones, 4 alarm towers, ziplines, and 4 **`MookDumpTruck`**s with scripted `Vehicle` `Order::Alert` charges |
| 60 | **Burning Scouts** | `59` / `level_ng_scout` | New Guinea Mission 2 (`WM_Bombardment2(mouse)[1]`): `230×90` Burning Jungle assault with `BurnBridge` + `Collapse`, 2 `MookArtilleryTruck`s, `MookMech`, beehive, `MookDoor` bunkers & 18 paradrop/truck/bombardment ambushes |
| 61 | **Tank Assault** | `60` / `level_ng_tanks` | New Guinea Mission 3 (`WM_Bombardment2(mouse)[2]`): `160×120` Burning Jungle armor climb with 4 Rocket Tanks, scripted `Launcher` (`MookTankMookLauncher` `Order::Face` + `Order::Alert`), `MookArtilleryTruck`, `MookMech` & 15 ambush triggers |
| 62 | **GR666 Swiss Army** | `61` / `level_ng_boss` | New Guinea Mission 4 (`WM_Bombardment2(mouse)[3]`): `190×90` Burning Jungle showdown against the flying/jumping **`BossTank` (GR666)** (`Boss/Boss_Tank`, 54-mesh rasterized 5-cluster boss with seeking rockets, airstrike launchers, Phase-2 core drop & `ShowHealthBar`), **`Intro_Boss_SwissArmy` (`111`)** cutscene & `BossPulseType.BattleStation` (`Swiss Army`) music (completing **New Guinea 4/4** on the 3D World Map!) |

### All 48 Bros — 1-to-1 Parity Against `Assembly-CSharp.dll`

Every bro (`0..47`) ships with a dedicated module in `src/player/bros/`, original body/gun/extra/portrait/projectile/special sprites, and verified C# + serialized Unity prefab behavior (primary, special, custom melee, passives, and animations). Cycle bros live with `Tab` or pick them in the Main Menu:

- **Signature primaries:** Spin up Brominator and Bro Caesar's miniguns, warp the screen with Bro in Black's `NoisyCricket` beam and WGSL shockwave shader, cook Broddock's grenades, or charge Brodator's spear and Bronan's broadsword. Fire Dirty Brory's staged-reload `.44 Magnum`, Burt Brommer's piercing `.50 cal` Elephant Gun, Ash's Boomstick, Indiana's grappling whip, and Cherry's hover gun.
- **Unique specials:** Call in and pilot Tank Bro's dual-weapon tank, steer BroDredd's `RemoteRocket` and Bronnar Jensen's RC bomb car, cycle Double Bro Seven's 4 ammo-selected spy gadgets, or serenade Mooks with Desperabro's mariachi band. Lock onto squads with Brobocop and Burt Brommer's guided shots, unleash Ash's Chainsaw Rampage, raise zombie allies with Broniversal Soldier, and teleport-frag with Seth Brondle, Snake Broskin, Broden, and The Brofessional.

### Destructible Chaos & Movement Parity

- **Terrain physics:** Every block has the health of its prefab: bullets, knives, and blasts wear it down to a passable dark backwall, what stood on it crumbles, a broken bridge loses the planks around the gap, and loose slabs shake, fall, and crush whoever is below.
- **No floating props:** Ground tiles beneath checkpoints convert into indestructible riveted `Steel` on collapse. A 2×2 cage is a solid block: it goes to pieces and frees the Hobro as soon as it loses a block below it or, in Hell, the chain that holds it. Trees, bushes, skull stakes, crates, and stacked scaffolding break into native wood, metal, and foliage shrapnel.
- **Fire, barrels & gore:** Normal, oil, acid, and propane barrels flash red before they go off, light each other, and launch flying `PropaneRocket`s, which carry whoever stands on them, push whoever is in their way, and crush them against a wall; the shots of the enemies light them, too; acid melts whoever it covers down to the skeleton. Heroes roll barrels, propane tanks, and wooden crates; a crate with a flag on it throws out a box of special ammo when it breaks; a tank that has rolled over flies off sideways. Flames spread over the ground and from trooper to trooper, who run from them and fall when the fire is out, jungle palms sway from blasts, and bodies keep taking damage until they fly apart into the parts of their own kind.
- **Tight platforming:** Variable hold-to-jump height, knife wall-climb with a short grip before the slide, shooting from the wall, ladder-top exit hop with one-way ladder tops, and one-way roof and tailgate colliders on the intro truck, which rams enemies and walls and falls when the ground below it breaks.
- **Acrobatics & foot dust:** Running, jumping, and landing bros and enemies kick up the original dust puffs. A hard landing with a held direction turns into a roll, and a jump against the edge of a ceiling swings the bro round it in a somersault.
- **Sprint:** Double-tap a direction or hold the dash button to run a third faster with the original dash frames and dust. A sprint of 2.5 s leaves the bro sweating and slow for 2.3 s.

### Enemies, Triggers & Full Mission Loop

- **Scripted triggers:** `Area`, `OnScreen`, and `Time` triggers execute collapses, fires, explosions, parachute drops, falling shells with a target line, boss cutscenes, and scripted camera moves with zoom that hold the hero still behind black bars. Hold the fire button to run such a move faster.
- **Enemy roster, vehicles, ziplines & bosses (`src/doodads/`, `src/enemies.rs`, `src/bosses/`, `src/final_bosses.rs`):** Patrolling `Mook`s that look, listen, and think as in the original (`src/doodads/mook_mind.rs`) and that the hero can throw (hold the melee button), sprinting/exploding `MookSuicide` bombers, `25 HP` rapid-minigun `MookBigGuy`s, leaping `MookDog`s, frontal-blocking `MookRiotShield`s, unarmed scouts who run to the nearest door of the mooks or alarm switch and alert the others with their cries (`src/scout.rs`, `src/alarms.rs`), `MookGrenadier`s whose grenades bounce and can be thrown back, `MookBazooka` RPG troopers whose missiles home in on the hero and can be shot down, hovering `MookJetpack` troopers, `MookParachute` drops, Aliens (`Xenomorph`, a `Facehugger` that leaps at the hero's face and leaves a xenomorph in his chest unless he flexes it off, a `Melter` that rolls and bursts into acid, a `Brute` that charges through walls, eggs that hatch them), `MookTruck`s that drive up and throw out seven troopers, armored **Rocket Tanks** & **Mook Launcher Tanks**, pilotable jetpack **MookMechs**, rideable **Ziplines** & **Elevators**, `Alarm` towers, `WallOfGuns` turrets, and 8 full campaign boss fights (**Terrorcopter**, **Alien Sandworm**, **Mammoth Tank**, **Mammoth Kopter**, **Alien Queen**, **Satan True Form**, **Mega Satan**, and **Goliath Mech**), each with a top-of-screen boss HP bar and a chain of explosions at the end. A level ends as in the original: by the helicopter next to a Satan (`src/helicopter.rs`), which anybody can shoot down so that another one has to come, by the death of its boss, at its far end, or on the giant elevator of the aliens.
- **Authentic Satan (`PureEvil`):** This unarmed comic villain blocks the final checkpoint and laughs maniacally on sight. When hit, he flees in panic and dies in his 22-frame demonic disintegration animation.
- **Presentation, saves & audio:** Includes a waving-flag Main Menu (`MODE: NORMAL / HARD / IRONBRO`, live `VOLUME`, `[LIBERATED]` mission markers, `CONTROLS` key rebinding, and `RESET PROGRESS`, which starts the campaign anew after a second press), Pause Menu (`Esc`), persistent disk saves (`progress.json`), the globe of the original, which shows what the enemies have taken and on which a helicopter flies to the next territory (`src/world_map/`), the flight to its first level, horizontal intro wipe, the "3 2 1 GO!" bar of the original with its announcer, 3.55 s bro rescue cutscenes, and the 13 boss and heavy-enemy cutscenes of the original, which stay until a button is pressed. A reactive HUD portrait, `+1` offscreen cage indicator, authentic `LevelOverScreen` `AREA LIBERATED` finale (flag-masked 3D title, torn comic edges, Mook/Satan kill icons, crimson clock, `UnlockDisplay` progress bar, and `P1` pixel flag), 48/48 announcer voiceovers, per-bro `SoundHolder` + `SoundHolderVoice` banks, and 473+ original WAV clips complete the loop.

## Controls

All keyboard bindings are rebindable in-game via **Main Menu / Pause → `CONTROLS`** (persisted automatically to `progress.json` with conflict swapping and `RESET DEFAULTS`). Default bindings:

| Action | Keyboard | Gamepad |
|---|---|---|
| Move / duck / ladder | `←/→/↑/↓` or `WASD` | Left Stick / D-Pad |
| Jump / wall-jump / wall-climb / jetpack | `Space` / `↑` / `W` / `C` / `K` | South (`A` / `×`) |
| Sprint | double-tap `←`/`→`, or hold `Left Shift` (not rebindable) | double-tap, or hold L1 |
| Fire (lands the helicopter on the world map, as Jump does) | `Z` / `J` / LMB | West (`X` / `□`) / R2 |
| Special | `X` / `L` | East (`B` / `○`) |
| Knife melee | `V` / `F` / `U` / RMB | North (`Y` / `△`) / R1 |
| Flex (throws a facehugger off) | `G` (not rebindable) | L2 |
| Cycle bro (debug) | `Tab` | — |
| Pause / Menu | `Esc` | Start |
| Respawn at checkpoint | `R` | Select |

## Commands

```bash
make extract-assets  # extract sprites, audio WAVs, and WM_Intro missions from Broforce.app
make extract-all     # dump the full Texture2D/AudioClip/TextAsset catalog into assets/local/all/
make decompile       # decompile Assembly-CSharp.dll into assets/local/decompiled/ (ilspycmd)
make verify-level    # byte-for-byte check of Level1a against the original TextAsset
make compare         # pixel-compare our Level1a start frame against the live original via MCP
make check           # cargo fmt --check + clippy -D warnings + 2673 unit/e2e tests
make build           # release build
make run             # build release and launch ./target/release/broforce-rs
```

## Workspace & `platformer-core`

The repository is a Cargo workspace: the game at the root and `crates/platformer-core`, a Bevy 2D platformer library with no Broforce dependencies. It provides:

- LDtk and Tiled map loaders, PNG tilesets and sprite sheets;
- deterministic 60 Hz tile physics: ledge grab and climb-up, ladders, one-way and moving decks, crouch and roll;
- smooth-follow and room-snap cameras;
- pickups, switches, locked doors, elevators, teleporters and triggers;
- data-driven cutscenes and hot reload of maps, cutscenes and images.

## Why This 2D Platformer Core Shines

Beyond Broforce parity, the repository doubles as a battle-tested 2D action-platformer core in Rust + Bevy:

- **Deterministic tile physics (`src/terrain.rs`, `src/player/movement.rs`):** Custom swept AABB collision without heavy physics-engine jitter — no tunneling through thin floors, one-way platforms, ladders, wall-drag/wall-climb, coyote time, jump buffering, and variable hold-to-jump arcs.
- **Full environmental destructibility & juice (`src/doodads/`, `src/vfx.rs`):** 256-mask broken-backwall autotiling, bullet tunnel carving, domino bridge collapses, delayed overhead ceiling crumbles, crushing falling crates and slabs, wood and fuel that burn and pass the fire on, blast-swaying foliage, gore ballistics, trauma screen shake, and a fullscreen WGSL shockwave distortion shader (`assets/shaders/distortion.wgsl`).
- **Modular hero & mission architecture (`src/player/bros/`, `src/level.rs`, `src/triggers.rs`):** Levels, scripted triggers, camera, parallax, cutscenes, HUD, and audio are decoupled from any single map, while deep hero mechanics (pendulum whip, camera-guided rockets, sticky Mook dynamite, Matrix bullet-return orbs, 4-way air-dash) live in clean per-bro modules.
- **Fast automated verification:** 2,673 headless unit and e2e tests run in seconds alongside offscreen Metal screenshot captures (`BF_SCREENSHOT` / `BF_CAM`) for instant physics and visual regression checks.

## Architecture

- **Core loop & world:** `src/main.rs` (Bevy app, system chains, offscreen capture hooks), `src/input.rs`, `src/save.rs` (persistent campaign progress, volume, modes, and key bindings), `src/level/` (`mod.rs`, `catalog.rs`, `parse.rs`, `tests.rs` — campaign registry and binary-extracted `.full` parser), `src/triggers.rs` (`TriggerManager`), `src/scenes.rs` (orders that events give to units), `src/parallax.rs`, `src/terrain/` (`mod.rs`, `grid.rs`, `collision.rs`, `crates.rs`, `collapse.rs`, `health.rs`, `render.rs`, `tests.rs`).
- **Combat & AI:** `src/player/` (`mod.rs`, `movement.rs`, `weapons.rs`, `specials.rs`, `parachute.rs`, `update.rs`, dedicated `bros/*.rs` modules, and `tests/*.rs`), `src/doodads/` (one file each: `cages.rs`, `checkpoints.rs`, `barrels.rs`, `falling_blocks.rs`, `fire.rs`, the enemies in `mooks.rs`, `mook_kinds.rs`, `mook_spawn.rs`, `mook_mind.rs` (what the soldiers think) with `mook_mind/runners.rs` (the bombers, the skinless, and the dogs), `reflexes.rs` (how they shoot and flinch), `brutes.rs`, `thrown_mooks.rs`, and `corpses.rs`, their bullets in `enemy_bullets.rs`, their grenades in `evil_grenades.rs`, Satan in `pure_evil.rs`, and what hits them in `hits.rs`, `explosions.rs`, and `pulses.rs`), `src/undead.rs` (dead soldiers of Hell who rise again), `src/dogs.rs` (dogs who eat corpses and grow or give birth), `src/undead_bomber.rs` (the fuses of the bombers), `src/warlock.rs` (portals that throw bombers), `src/boomer.rs` + `src/acid.rs` + `src/maggots.rs` (vomit, the hero and the enemies who melt in acid, and what bursts out of a boomer or a soul catcher), `src/eggs.rs` + `src/face_hugger.rs` + `src/melter.rs` (alien eggs and what hatches out of them), `src/lost_soul.rs` (burning skulls that dive at the hero), `src/hell_brute.rs` (walls of flame), `src/flame_worm.rs` (the worms that Satan calls), `src/bone_worm.rs` (the mini-boss of Hell), `src/enter_portal.rs` + `src/exit_portal.rs` (the ways into Hell and out of it), `src/beefy_satan.rs` + `src/force_field.rs` + `src/fireballs.rs` (the fight with Satan), `src/hanging.rs` (bodies on ropes), `src/gore.rs` (blood and body parts), `src/beheading.rs` (head shots), `src/roofs.rs` (roofs, huts, and boards that fall), `src/skulls.rs` (hills of skulls that crumble, and a pile that loses them), `src/big_blocks.rs` (statues and big blocks that break together), `src/stains.rs` (blood on blocks and on the back wall), `src/slime.rs` (slime that eats the blocks), `src/alien_earth.rs` (the bones and the green blood of alien earth), `src/alien_flesh.rs` (flesh that grows again and throws the hero up), `src/mouth_pipes.rs` (pipes that swallow the hero and the shots), `src/chains.rs` + `src/corpse_cages.rs` (cages on chains), `src/hell_air.rs` (embers, smoke, torches, lanterns), `src/blood_pool.rs` (pools that ripple and run out), `src/cross.rs` (crosses and their seagulls), `src/pigs.rs` (pigs that carry the hero and crush whom they fall on), `src/spikes.rs` (spikes and barbed wire), `src/saw_blade.rs`, `src/beehive.rs`, `src/doors.rs`, `src/decor.rs` (bushes, pots, skulls, and scaffolds that break), `src/cars.rs` (cars that break, fall, and blow up), `src/soul_turret.rs` (the skull turrets of Hell), `src/blows.rs` (what strikes these solid things), `src/villagers.rs` + `src/pathing.rs` + `src/player/walker.rs` (villagers who take a gun, find their way, and fight beside the hero), `src/boss_strikes.rs` (melee strikes at vehicles and bosses), `src/ammo_box.rs` (special ammo out of crates), `src/vehicles/` (`mod.rs`, `hero_truck.rs`, `tanks.rs`, `trucks.rs`, `dump_truck.rs`, `gun_placement.rs`, `motorbike.rs`, `drill_carrier.rs`, `blimp.rs` — vehicles and emplacements that bring troopers or man turrets), `src/scout.rs` + `src/mook_doors.rs` + `src/alarms.rs` + `src/alarm_wave.rs` (who raises the alarm and who comes), `src/hearing.rs` (what the enemies hear and how the aliens look for it), `src/alien_war.rs` (how the aliens and the soldiers fight each other), `src/lurker.rs` (the soldier who waits in the grass), `src/ziplines.rs` (cables between two posts), `src/transformer.rs` (the box on a telephone pole), `src/enemies.rs` (Tanks, Terrorcopter boss), `src/land_mine.rs` (mines around their signs), `src/block_fires.rs` (blocks that burn and pass the fire on), `src/bosses/` (one file each: `elevators.rs`, `wall_of_guns.rs`, the pilotable `mech.rs`, and the bosses `sandworm.rs` and `mammoth.rs`), `src/final_bosses.rs` (Mammoth Kopter, Alien Queen, Mega Satan & Goliath Mech bosses).
- **VFX, audio & UI:** `src/vfx.rs` + `assets/shaders/distortion.wgsl`, `src/heat_haze.rs` + `assets/shaders/heat_haze.wgsl`, `src/audio.rs`, `src/footsteps.rs` (steps, jumps, and landings on every kind of floor), `src/menu.rs`, `src/hud.rs`, `src/health_bar.rs`, `src/intro.rs`, `src/cutscene.rs`, `src/boss_cutscene.rs` + `assets/shaders/evil_flag.wgsl`, `src/layers.rs` (the four cameras of the picture), `src/weather.rs` (sky, rain, colours, and flashes of a level), `src/grade.rs` + `assets/shaders/grade.wgsl` (colour tables), `src/glow.rs` + `assets/shaders/glow.wgsl`, `assets/shaders/force_field.wgsl`, `src/rain.rs`, `src/ambience.rs`, `src/extraction.rs`, `src/world_map/` + `assets/shaders/world_map.wesl` and `portal_swirl.wgsl` (the globe with its territories, the helicopter, the general, and the gate to Hell), `src/flight.rs` (the helicopter on its way to another territory), `src/flow.rs`.
- **Assets & scripts:** `src/assets/` (`BRGA` loader + generated prefab tables) and `scripts/` (UnityPy extractors and byte-for-byte level verifier).
