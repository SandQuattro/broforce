#!/usr/bin/env python3
"""Extract complete original Broforce audio banks (per-bro SoundHolder +
SoundHolderVoice, SoundHolderAnnouncer for all 48 bros + announcer events,
multi-variant world SFX, and signature special SFX) into `assets/local/audio/bank/`
and generate `src/assets/bro_audio.rs`.

All AudioClips are extracted from `/Applications/Broforce.app` (gitignored).
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import extract_bro_defs as D  # noqa: E402
import extract_broforce_assets as A  # noqa: E402
import extract_level1_prefabs as E  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "assets" / "local" / "audio" / "bank"
RS_OUT = ROOT / "src" / "assets" / "bro_audio.rs"

# Maps our 48-bro IDs (0..=47) to their SoundHolderAnnouncer field name.
# The 6 bros added after the CAB announcer snapshot (35..=40) fall back to their
# direct AudioClip names in sharedsounds.assetbundle below.
ANNOUNCER_FIELDS: dict[int, str] = {
    0: "Rambro",
    1: "Brommando",
    2: "BaBroracus",
    3: "BrodellWalker",
    4: "BroHard",
    5: "McBrover",
    6: "Blade",
    7: "BroDredd",
    8: "Brononymous",
    9: "SnakeBroSkin",
    10: "Brominator",
    11: "Brobocop",
    12: "IndianaBrones",
    13: "AshBrolliams",
    14: "Nebro",
    15: "BoondockBros",
    16: "Brochete",
    17: "BronanTheBrobarian",
    18: "EllenRipbro",
    19: "TimeCopVanDamme",
    20: "BroniversalSoldier",
    21: "ColJamesBroddock",
    22: "CherryBroling",
    23: "MadMaxBrotansky",
    24: "TheBrode",
    25: "DoubleBroSeven",
    26: "Predabro",
    27: "TheBrocketeer",
    28: "BroHeart",
    29: "TheBrofessional",
    30: "Broden",
    31: "TheBrolander",
    32: "DirtyBrory",
    33: "TankBro",
    34: "BroLee",
    41: "BroneyRoss",
    42: "LeeBroxmas",
    43: "BronnarJensen",
    44: "HaleTheBro",
    45: "Broc",
    46: "TollBroad",
    47: "TrentBroser",
}

ANNOUNCER_DIRECT_CLIPS: dict[int, list[str]] = {
    35: ["Xebro Warrior Princess2"],
    36: ["Demolition Bro1"],
    37: ["Burt Brommer1"],
    38: ["Seth Brondle2"],
    39: ["Broffy Vampire Slayer1"],
    40: ["Desperabro3"],
}

# Female Expendabro/TankBro fallback voice when SoundHolderVoice is unset on prefab.
FEMALE_VOICE_IDS = {18, 22, 24, 33, 35, 39, 46}

# World & signature SFX clip lists (deduplicated into the same bank).
EXTRA_BANKS: dict[str, list[str]] = {
    "ANNOUNCER_BROFORCE": ["BROFORCE no guitar"],
    "WORLD_EXPLOSION": [
        "ExplosionBig1_Slow_Short_Violent",
        "ExplosionMediumBig1_Short",
        "ExplosionBigFadeSlow1",
        "ExplosionBigFadeSlow2",
    ],
    "WORLD_MOOK_DEATH": [
        "Medium Mook Death",
        "Medium Mook Death2",
        "Medium Mook Death3",
        "Medium Mook Death4",
        "Medium Mook Death5",
        "Medium Mook Death6",
    ],
    "WORLD_MOOK_ALERT": [
        "Medium Mook Huh",
        "Medium Mook Huh2",
        "Medium Mook Huh3",
        "Medium Mook Huh4",
        "Medium Mook Huh5",
        "Medium Mook Huh6",
    ],
    "WORLD_GIB_SPLAT": [
        "Blood_Splat_Gib01_Short",
        "Blood_Splat_Gib09_Short",
        "Blood_Splat_Gib13_Short",
        "Blood_Splat_Gib18_Short",
    ],
    "WORLD_DIRT_BREAK": [
        "SandBreak1_Shorter",
        "SandBreak2_Low_Shorter",
        "SandBreak4_Shorter_Soft",
        "SandBreak6_Puff_Short",
        "SandBreak8_Puff_Soft",
    ],
    "WORLD_WOOD_BREAK": [
        "Hit_SwordStabWood_Rumble1_Short",
        "Hit_SwordStabWood_Rumble2_Short",
    ],
    "WORLD_DOOR_OPEN": [
        "DoorOpenClose4_v3_w",
        "DoorOpenClose4_v4_2",
        "DoorOpenClose4_v5_2",
    ],
    "WORLD_DOOR_CLOSE": [
        "DoorClose1_ShortV",
        "DoorClose2_short",
    ],
    "WORLD_DOOR_BREAK": [
        "Smash_WoodBreak01",
        "Smash_WoodBreak02",
        "Smash_WoodBreak03",
        "Smash_WoodBreak04",
    ],
    # `CheckPoint.flagRaiseAudioClip` and `SpatialSound.sound` of a super checkpoint.
    "WORLD_SUPER_CHECKPOINT": ["BF_Checkpoint_Platform"],
    "WORLD_FLAG_FLAP": ["BF_FlagLoop"],
    "WORLD_MOOK_DOOR_BLAST": ["BF_EnemyDoor_LastExplosion"],
    # `effortSounds` and `hitSounds` of `blockPrefabFalling`.
    "WORLD_SLAB_SHAKE": [
        "Smash_Gravestone2Rumble",
        "Smash_Gravestone3Rumble",
        "Smash_HugeRockRip2Rumble",
    ],
    "WORLD_SLAB_HIT": [
        "Hit_LargeRockSmash2Short",
        "Hit_LargeRockSmash2ShortLow",
        "Hit_LargeRockSmash3Short",
    ],
    # `hitSounds` of `SandbagBlock`, and `TrashBag.trashSound`.
    "WORLD_SANDBAG_LAND": [
        "Wood Thunk12 Short",
        *(f"Wood Thunk{i}" for i in (11, 4, 1)),
    ],
    "WORLD_TRASH_BREAK": ["TrashSound_mixdown"],
    "WORLD_BUSH_HIT": ["Hit_Bush_Leaves3", "Hit_Bush_Leaves2", "Hit_Bush_Leaves1"],
    "WORLD_BUSH_DEATH": [f"Hit_Leaves{i:02}" for i in range(1, 6)],
    "WORLD_SKULL_BREAK": ["BoneBreak_Small01", "BoneBreak_Small02_short"],
    "WORLD_POT_BREAK": [
        "Pot_Break_SoundDogs_2",
        "Pot_Break_SoundDogs3",
        "PotBreak_SoundDogs1",
    ],
    "WORLD_BOTTLE_BREAK": ["GlassSmall4Short", "GlassSmall3Short", "GlassSmall2Short"],
    "WORLD_STONE_BREAK": [
        "BrounceStone3_Metal2_Short",
        "BrounceStone3_Metal2",
        "BrounceStone3",
    ],
    "WORLD_SATAN_LAUGH": [
        "Beefy Satan Laugh2",
        "Beefy Satan Laugh3",
        "Beefy Satan Laugh4",
    ],
    "WORLD_SATAN_DEATH": [
        "Beefy Satan Death1",
        "Beefy Satan Death2",
        "Beefy Satan Death4",
        "Beefy Satan Death5",
    ],
    # `SoundHolder` of both forms of the `SatanMiniboss`: `attackSounds`,
    # `specialSounds`, `special2Sounds`, `powerUp`, `attack2Sounds`, `attack3Sounds`,
    # `attack4Sounds`, `dizzieSounds`, `greeting`, `fallHitSound`, `hitSounds`,
    # `laughSounds`, `special3Sounds`, and `bassDrop`.
    "WORLD_SATAN_SHOT": [f"Beefy Satan Fireball vocal{i}" for i in range(1, 7)],
    "WORLD_SATAN_CHANT_START": [f"Beefy Satan Forcechant Start{i}" for i in (1, 2)],
    "WORLD_SATAN_CHANT_END": [f"Beefy Satan Forcechant End{i}" for i in (1, 4)],
    "WORLD_SATAN_CHANT": [f"Beefy Satan Forcechant Loop{i}" for i in (1, 2)],
    "WORLD_SATAN_JUMP": [f"Beefy Satan Jump{i}" for i in (1, 6, 7, 2)],
    "WORLD_SATAN_LAND": [f"Beefy Satan Land jump{i}" for i in (4, 3, 1)],
    "WORLD_SATAN_ARM": ["BF_Satan_SwingArmL", "BF_Satan_SwingArmR"],
    "WORLD_SATAN_DIZZY": [f"Beefy Satan Forcechant End{i}" for i in (4, 3, 2)],
    "WORLD_SATAN_GREET": [f"Beefy Satan Broforce{i}" for i in (9, 5, 3)],
    "WORLD_SATAN_STOMP": ["Smash_Stomp1", "Smash_Stomp2"],
    "WORLD_BASS_DROP": ["RumbleQuake"],
    # `SoundHolder Mook Dolf` (`DolphLundrenSoldier`, `DoodadType.Miniboss = 9`, var 2).
    "WORLD_DOLF_SIEGE": [
        "Dolph Siege Mode6",
        "Dolph Siege Mode5",
        "Dolph Siege Mode10",
        "Dolph Siege Mode11",
    ],
    "WORLD_DOLF_LAUGH": ["Dolph Laugh1", "Dolph Laugh2", "Dolph Laugh3"],
    "WORLD_DOLF_GREET": ["Dolph Hah4", "Dolph Hah1", "Dolph Hah5"],
    "WORLD_DOLF_THROW": [
        "Dolph Throw Grenade1",
        "Dolph Throw Grenade2",
        "Dolph Throw Grenade3",
        "Dolph Throw Grenade4",
    ],
    "WORLD_DOLF_JUMP": ["Dolph Jump5", "Dolph Jump2", "Dolph Jump3"],
    "WORLD_DOLF_LAND": ["Dolph Land Rah1", "Dolph Land Rah2", "Dolph Land Rah3"],
    "WORLD_DOLF_RISE": [
        "Dolph Rise from Dead2",
        "Dolph Rise from Dead7",
        "Dolph Rise from Dead6",
    ],
    "WORLD_DOLF_HIT": [
        "Dolph Get Hit1",
        "Dolph Get Hit7",
        "Dolph Get Hit6",
        "Dolph Get Hit2",
        "Dolph Get Hit3",
        "Dolph Get Hit4",
        "Dolph Get Hit5",
    ],
    "WORLD_DOLF_DEATH": ["Dolph Death1", "Dolph Death2", "Dolph Death3", "Dolph Death4"],
    "WORLD_DOLF_DASH": ["SonicBoom1", "SonicBoom2"],
    "WORLD_FIRE_SATAN_SHOT": [
        "FlameThrower_ShotEnd3_Short",
        "FlameThrower_ShotEnd4_Shhort",
        "FlameThrower_ShotEnd2_Shorter",
        "FlameThrower_ShotBurst3_Shorter",
        "FlameThrower_ShotBurst4_Shorter",
    ],
    "WORLD_FIRE_SATAN_DEATH": [f"Fire Satan Death{i}" for i in (4, 5, 6)],
    "WORLD_FIRE_SATAN_JUMP": [f"Fire Satan Disappear to black{i}" for i in (6, 5, 3, 1)],
    "WORLD_FIRE_SATAN_LAND": [f"Fire Satan Appear from black{i}" for i in (8, 1, 3)],
    "WORLD_FIRE_SATAN_GREET": [f"Fire Satan Broforce{i}" for i in (2, 3, 6)],
    "WORLD_FIRE_SATAN_LAUGH": [f"Fire Satan Laugh{i}" for i in (1, 2, 3)],
    "WORLD_SATAN_SKULL": ["BF_Satan_FloatingSkull_Loop"],
    # `SoundHolder` of the `SatanForceField`: `defendSounds`, `deathSounds`, and
    # `powerUp`.
    "WORLD_FIELD_HIT": ["ForceFieldHit_Short", "ForceFieldHit_Short2", "ForceFieldHit_Short3"],
    "WORLD_FIELD_DEATH": ["Forcefield_Death"],
    "WORLD_FIELD_HUM": ["LaserBeam_Loop46"],
    "WORLD_GRENADE_BOUNCE": [
        "MetalGrenadeBounce1_low",
        "MetalGrenadeBounce2_low",
    ],
    "WORLD_MOOK_PANIC": [
        "Heavy Mook Panic Scream1",
        "Heavy Mook Panic Scream2",
        "Heavy Mook Panic Scream3",
        "Heavy Mook Panic Scream4",
    ],
    # `SkinnedMook`: `fallHitSound`, `specialAttackSounds`, and `special4Sounds`.
    "WORLD_BODY_FALL": ["Hit_KickPad1", "Hit_KickPad2", "Hit_KickPad3"],
    "WORLD_SKINLESS_GRAB": ["Feral Grab5", "Feral Grab8", "Feral Grab9", "Feral Grab2"],
    "WORLD_SKINLESS_MURMUR": ["Feral Grab8", "Feral Grab9", "Feral Grab4"],
    # `HangingCorpseCage`: `hitSounds` and `deathSounds`; `Sound.chainJangles`
    # and `Sound.chainSnap`.
    "WORLD_CAGE_LAND": ["CarLand1", "CarLand2"],
    "WORLD_CAGE_BURST": ["GlassCarCrash3", "GlassCarCrash6", "GlassCarCrash5", "GlassCarCrash7"],
    "WORLD_CHAIN_JANGLE": [
        "chainJangle2",
        "chainJangle3",
        "chainJangle4",
        "chainJangle5",
        "chainJangle6",
    ],
    "WORLD_CHAIN_SNAP": ["Chain_Break2"],
    # `deathSounds` of the `SoundHolder` of `Spikes`.
    "WORLD_IMPALE": ["KnifeStabSwack1", "KnifeStabGutsish2", "KnifeStabGutsish3"],
    # `effortSounds` and `hitSounds` of the `SoundHolder` of the barbed wire.
    "WORLD_WIRE_CUT": [
        "KnifeStabCut1",
        "KnifeStabCut2",
        "KnifeStabCut3",
        "KnifeStabCut4",
        "KnifeStabCut4_High",
        "KnifeStabCut5_High",
        "KnifeStabCut6_High",
    ],
    "WORLD_WIRE_LAND": ["MetalBreak1_ShortSoft", "MetalBreak3_ShortSoftTinny"],
    # `SoundHolder` of the `UndeadTrooper`: `greeting`, `panic`, `deathSounds`,
    # `powerUp`, and `resurrect`.
    "WORLD_UNDEAD_ALERT": [
        "Undead Mook Hah Attack5",
        "Undead Mook Hah Attack6",
        "Undead Mook Hah Attack7",
        "Undead Mook Hah Attack8",
        "Undead Mook Hah Attack9",
        "Undead Mook Hah Attack3",
    ],
    "WORLD_UNDEAD_PANIC": [
        "Undead Mook Panic Scream1",
        "Undead Mook Panic Scream2",
        "Undead Mook Panic Scream3",
        "Undead Mook Panic Scream4",
    ],
    "WORLD_UNDEAD_DEATH": [
        "Undead Mook Death2_Short",
        "Undead Mook Death2_Short2",
        "Undead Mook Death5_Short",
        "Undead Mook Death5_Short2",
    ],
    "WORLD_UNDEAD_WAKE": [
        "Warlock Spell Chant End7",
        "Warlock Spell Chant End9_Short",
        "Warlock Spell Chant End8_Short",
        "Warlock Spell Chant End14",
        "Warlock Spell Chant End6_Short",
    ],
    "WORLD_UNDEAD_RISE": [
        "Undead Mook Revive12",
        "Undead Mook Revive13",
        "Undead Mook Revive9",
        "Undead Mook Revive14",
        "Undead Mook Revive6",
        "Undead Mook Revive3",
    ],
    # `SoundHolder` of the `MookDog`: `greeting`, `panic`, `hitSounds`,
    # `special2Sounds`, `specialSounds`, and `powerUp`.
    "WORLD_DOG_ALERT": ["Bark5lowloudShorter", "Bark6lowloudShorter", "Bark7lowShorter"],
    "WORLD_DOG_PANIC": [f"GrowlHigh{i}" for i in (1, 2, 3)],
    "WORLD_DOG_DEATH": ["bleh2"],
    "WORLD_DOG_LEAP": [
        "Growl4lowShorter",
        "Growl6lowShorter",
        "Growl7lowshort",
        "Growl5lowShorter",
    ],
    "WORLD_DOG_MUNCH": [
        "LickingLip2",
        "LickingLip3",
        "LickingLip1Short",
        *(f"Splat_WetFoodDrop{i}" for i in (1, 2, 3)),
    ],
    "WORLD_DOG_HOWL": ["Howl4_v2_low", "Howl4_v2_low2"],
    # `SoundHolder` of the `HellDog`: `greeting`, `panic`, `deathSounds`,
    # `effortSounds`, `special2Sounds`, `powerUp`, and `special3Sounds`.
    "WORLD_HELL_DOG_ALERT": [
        "Undead Beast Growl1",
        "Undead Beast Growl2",
        "Undead Beast Growl3",
        "Undead Beast Growl4",
    ],
    "WORLD_HELL_DOG_PANIC": [f"UD Beast Panic{i}" for i in range(1, 8)],
    "WORLD_HELL_DOG_DEATH": [f"UD Beast Death{i}" for i in range(1, 6)],
    "WORLD_HELL_DOG_JUMP": [f"UD Beast Huff Jump{i}" for i in range(1, 7)],
    "WORLD_HELL_DOG_MUNCH": [f"Undead Beast Munch{i}" for i in (3, 4, 6, 1, 2)],
    "WORLD_HELL_DOG_BIRTH": [
        "UD Beast Birth1_Shorter",
        "UD Beast Birth2",
        "UD Beast Birth4",
        "UD Beast Birth5_Shorter",
    ],
    "WORLD_HELL_DOG_SPIT": [f"UD Beast Get Hit{i}" for i in range(5, 10)],
    # `SoundHolder` of every `Mook`: `dismemberSounds` and `bleedSounds`.
    "WORLD_BEHEAD": ["Decapitation1_Crack", "Decapitation2_Crack", "Decapitation3"],
    "WORLD_NECK_SQUIRT": [
        "Blood_Squirt1",
        "Blood_Squirt2",
        "Blood_Squirt2_Short",
        "Blood_Squirt3",
        "Blood_Squirt4",
        "Blood_Squirt5",
    ],
    # `SoundHolder` of the `MookSuicideUndead`: `specialSounds`, `dashSounds`,
    # `dizzieSounds`, and `deathSounds`.
    "WORLD_BOMBER_CHARGE": [f"Undead Exploder Charge FIX{i}" for i in (5, 9, 4, 1)],
    "WORLD_BOMBER_LEAP": [f"Undead Mook Exploder Jump{i}" for i in (3, 4, 1)],
    "WORLD_BOMBER_DIZZY": [f"Undead Mook Stun{i}" for i in (3, 4, 5, 1, 2)],
    "WORLD_BOMBER_DEATH": [
        "Melter Explode10",
        "Melter Explode9_Shortened",
        "Melter Explode7_Shortened",
        "Melter Explode4_Shortened",
        "Melter Explode3_Shortened2",
    ],
    # `SoundHolder` of the `Warlock`: `greeting`, `panic`, `hitSounds`, and
    # `attackSounds`; the clips of the `WarlockPortal`.
    "WORLD_WARLOCK_ALERT": [f"Warlock Laugh{i}_Short" for i in (1, 2, 3)],
    "WORLD_WARLOCK_PANIC": [f"Warlock Panic Scream{i}" for i in range(1, 6)],
    "WORLD_WARLOCK_DEATH": [f"Warlock Death{i}" for i in (1, 2, 3, 9, 7)],
    "WORLD_WARLOCK_SPELL": [f"Warlock Spell Summon Broken{i}" for i in (2, 3, 5, 6)],
    "WORLD_PORTAL_OPEN": ["channel_start"],
    "WORLD_PORTAL_CLOSE": ["channel_end"],
    "WORLD_PORTAL_THROW": ["Throw_Golf4"],
    # `HeroLevelExitPortal`: `spawnPortalClip`, `openPortalClip`, `lightningClips`, and
    # its `AudioSource`.
    "WORLD_EXIT_PORTAL_SPAWN": ["Energy_Shot2_Short"],
    "WORLD_EXIT_PORTAL_OPEN": ["Explo_Large_Energy_Elec"],
    "WORLD_EXIT_PORTAL_ZAP": [
        "Explo_Small_Electricity1_Short",
        "Explo_Small_Electricity2_Short",
        "Explo_Electric1_Short",
        "Explo_Electric2_ShortRumble",
    ],
    "WORLD_EXIT_PORTAL_LOOP": ["MagicCloud_RumbleLoop"],
    # `SoundHolder` of the `MookHellBoomer`: `greeting`, `panic`, `hitSounds`,
    # and `attackSounds`.
    "WORLD_BOOMER_ALERT": [f"Boomer_Startled{i}" for i in (1, 2, 8, 6, 7)],
    "WORLD_BOOMER_PANIC": [f"Boomer Panic Scream{i}" for i in (3, 4, 8, 7)],
    "WORLD_BOOMER_DEATH": ["Boomer Stun2", "Boomer Rise from dead2"],
    "WORLD_BOOMER_VOMIT": [f"VomitSingle{i}_Short" for i in range(3, 10)],
    # `SoundHolder Undead BigGuy`: `greeting`, `panic`, and `hitSounds`.
    "WORLD_HELL_BRUTE_ALERT": [f"Undead Heavy Mook Hah{i}" for i in (1, 3, 5, 6)],
    "WORLD_HELL_BRUTE_PANIC": [f"Undead Heavy Mook Panic Scream{i}" for i in (1, 5, 3, 4)],
    "WORLD_HELL_BRUTE_DEATH": [
        "Undead Heavy Mook Death1_Short",
        "Undead Heavy Mook Death2_Short",
        "Undead Heavy Mook Death5_Short",
        "Undead Heavy Mook Death3_Shoty",
    ],
    # `SoundHolder Lost Soul`: `greeting`, `specialSounds`, `attack2Sounds`,
    # `panic`, and `hitSounds`.
    "WORLD_LOST_SOUL_ALERT": [f"Lost Soul Rise from dead{i}" for i in (1, 2, 3, 4)],
    "WORLD_LOST_SOUL_HIT": [f"Lost Soul Get Hit{i}" for i in range(1, 7)],
    "WORLD_LOST_SOUL_CHARGE": [f"Lost Soul Charge{i}" for i in (1, 2, 5, 3)],
    "WORLD_LOST_SOUL_PANIC": [f"Lost Soul Panic Scream{i}" for i in (1, 2, 3)],
    "WORLD_LOST_SOUL_DEATH": ["Lost Soul Huh4", "Lost Soul Huh5"],
    # `SoundHolder AlienSandWorm` of the bone worms: `powerUp`, `greeting`,
    # `panic`, `attack2Sounds`, `attack3Sounds`, `chokeSounds`,
    # `dismemberSounds`, and `deathSounds`.
    "WORLD_WORM_RISE": ["BF_BoneWurm_RiseFromBelow"],
    "WORLD_WORM_GREET": ["Boss Alien Greet"],
    "WORLD_WORM_PANIC": ["Boss Alien Death Scream5_Short"],
    "WORLD_WORM_SPIT": [f"Alien Spit Trap{i}" for i in (2, 3, 4, 1)],
    "WORLD_WORM_VOMIT": [f"Melter_Suction{i}" for i in range(1, 6)],
    "WORLD_WORM_VOMIT_ROAR": [f"Boss Alien long roar Vomit Loop{i}" for i in (1, 2)],
    "WORLD_WORM_CRACK": [
        "Foot_GoopSlime3_Walk10 Soft",
        "Foot_GoopSlime3_Walk11 Soft",
        "Foot_GoopSlime3_Walk27 Soft",
        "Decapitation1_Crack",
        "Decapitation2_Crack",
        "Squish_Blood_Flesh02",
        "Squish_Blood_Flesh01",
    ],
    "WORLD_WORM_DEATH": [f"Boss Alien Death Scream{i}" for i in range(1, 5)],
    "WORLD_MAGGOT_SQUISH": ["Squish_WetSlimeHit1", "Squish_WetSlimeHit2"],
    # `SoundHolder Slime`: `attack3Sounds`.
    "WORLD_VOMIT_SPLAT": [
        "Foot_GoopSlime2_Lift27 Soft",
        "Foot_GoopSlime3_Walk27 Soft",
        "Foot_GoopSlime3_Walk11 Soft",
        "Foot_GoopSlime3_Walk10 Soft",
    ],
    # `SoundHolder Slime`: `specialSounds`.
    "WORLD_SLIME_SIZZLE": [f"Steam_Sizzle_AcidBurn{i}" for i in (2, 3, 4, 5)],
    # `unitMeltingPrefab`.
    "WORLD_MELT": [
        "Melter Melt3_Better",
        "Melter Melt4",
        "Melter Melt5",
        "Melter Melt6_Better",
        "Melter Melt7",
        "Melter Melt8",
        "Melter Melt8_Extra",
    ],
    # `SawBlade`: `hitSound`, `detachedHitSound`, `detachSound`, `bounceSound`,
    # `terrainHitSound`, `deathSound`, and its `AudioSource`.
    "WORLD_SAW_CUT": ["sawblade_cut"],
    "WORLD_SAW_LOOSE_CUT": ["Hit_SwordStabEarth_Rumble1"],
    "WORLD_SAW_DETACH": ["BF_Saw_Detach"],
    "WORLD_SAW_BOUNCE": [
        *(f"Foot_Metal3_BootRun{i}" for i in ("03", "04", "05", "09", "13")),
        "BrounceStone3_Metal2",
    ],
    "WORLD_SAW_GRIND": [f"BF_Saw_Collide0{i}" for i in (4, 2, 3, 1)],
    "WORLD_SAW_BREAK": ["MetalBreak1"],
    "WORLD_SAW_HUM": ["BF_Saw_Idle_Loop"],
    # `engineRollingClip` and `engineSettleClip` of the `MookTruck`.
    "WORLD_TRUCK_ENGINE": ["Truck_Explorer_Loop_X3"],
    "WORLD_TRUCK_STOP": ["DumpTruck_DumpStop_Short"],
    # The same of the `Tank`s, and `engineTurningClip`.
    "WORLD_TANK_ENGINE": ["Diesel_Engine1_low_bass"],
    "WORLD_TANK_TURN": ["Diesel_Engine_Turn_2_Bass"],
    "WORLD_TANK_SETTLE": ["Diesel_Engine_Stop_Quick2"],
    # `MookMotorBike`: `engineRollingClip`; `SoundHolder Car`: `effortSounds` and
    # `hitSounds`.
    "WORLD_BIKE_ENGINE": ["MotorBike_Engine5_High"],
    "WORLD_BIKE_HOOT": ["Car-hooter-sfx_Short", "Car-hooter-sfx_Short2"],
    "WORLD_CAR_LAND": ["CarLand1", "CarLand2"],
    # `DrillCarrier`: its `AudioSource`, `stopSound` and `throwSound`.
    "WORLD_DRILL": ["Tank_Loop2"],
    "WORLD_DRILL_STOP": ["Lift_LargePlatformStop06"],
    "WORLD_DRILL_THROW": ["Throw_Golf4"],
    # `SoundHolder Blimp Balloon`: `hurtSounds`.
    "WORLD_BALLOON_TEAR": [
        "textile-tearing_Short1_Short",
        "textile-tearing_Short2_Short",
        "textile-tearing_Short3_2",
        "textile-tearing_Short4_2",
        "textile-tearing_Short3_2_Short",
        "textile-tearing_Short4_Short",
    ],
    # `SoundHolder Block Falling` of the `DoodadBeehive`: `deathSounds`; the
    # `AudioSource` of its bees.
    "WORLD_BEEHIVE_BURST": [f"Smash_StoneColumn{i}" for i in range(1, 5)],
    "WORLD_BEES": ["bee-hive-loop_lower2"],
    # `WallOfGuns`: `openingClip` and `finishOpeningClip`; `SoundHolder Rocket`:
    # `attackSounds`; `SoundHolder Metal`: `deathSounds`.
    "WORLD_TURRET_RISE": ["Machery_Raise_Shorter"],
    "WORLD_TURRET_STOP": ["Machery_Stop_Short"],
    "WORLD_TURRET_SHOT": [
        "RocketLauncher_Shot35_Short_Punchy",
        "RocketLauncher_Shot36_short_Punchy",
        "RocketLauncher_Shot37_very_Short",
    ],
    "WORLD_TURRET_BREAK": [
        *(f"MetalBreak{i}" for i in (1, 2, 3)),
        "MetalBreak4_spark",
        "MetalBreak5",
    ],
    # `SoundHolder Villager`: `attackSounds`, `attack2Sounds`, `deathSounds` and
    # `special4Sounds`; `MobileSwitch`: `soundEffect` and `activateDelayedSoundEffect`.
    "WORLD_VILLAGER_SHOT": [f"Gun_Pistol_Shot0{i}_Soft" for i in (1, 2, 3, 5)],
    "WORLD_VILLAGER_UPGRADED_SHOT": [f"Gun_Pistol_Shot0{i}" for i in (1, 2, 3, 5)],
    "WORLD_VILLAGER_DEATH": ["bleh2"],
    "WORLD_VILLAGER_PANIC": [
        f"scream{i}" for i in (10, 11, 13, 14, 17, 19, 20, 23, 24, 29, 30, 32, 33)
    ],
    "WORLD_VILLAGER_PROMOTED": [f"Gun_Reload_Weapon0{i}_Bass" for i in (3, 7)],
    "WORLD_VILLAGER_USED": ["Gun_Ammo_Pickup04"],
    "WORLD_VILLAGER_ARMED": ["Gun_Ammo_Pickup02"],
    # `SoundHolder Ammo`: `effortSounds`, `hitSounds` and `deathSounds`.
    "WORLD_AMMO_LAUNCH": ["Gun_Reload_Weapon02_Short_delay"],
    "WORLD_AMMO_BOUNCE": [f"Hit_ImpactWood0{i}" for i in (1, 3, 4)],
    "WORLD_AMMO_TAKEN": ["Gun_Ammo_Pickup04"],
    # `SoundHolder Rambro` of the `Denizen1`: `attack2Sounds`.
    "WORLD_DENIZEN_SHOT": ["RocketLauncher_Shot37", "RocketLauncher_Shot04"],
    # `SoundHolder JungleSeagull`: `defendSounds` and `effortSounds`.
    "WORLD_GULL_SQUAWK": [f"Parrot_Squawk{i}" for i in ("02", "03", "05", "12")],
    "WORLD_GULL_FLAP": [f"45682{i}_SOUNDDOGS__wi" for i in (3, 4, 5, 6)],
    # `AlienEggExplosive`: `eggPulseSound`, `eggOpenSound` and `slimeDripSound`;
    # `SoundHolder Alien Egg`: `deathSounds`.
    "WORLD_EGG_PULSE": ["Eggsack Pulse1", "Eggsack Pulse2"],
    "WORLD_EGG_OPEN": [f"Eggsack Burst{i}" for i in (1, 2, 3)],
    "WORLD_EGG_DRIP": [
        "Melter Explode8 Slime Spit",
        "Melter Explode9 Slime Spit V",
        "Melter Explode10 Slime Spit",
    ],
    "WORLD_EGG_DEATH": [f"Blood_Splat_Gib{i}" for i in ("01", 16, 17)],
    # `SoundHolder Alien Flesh Terrain`: `deathSounds`, `specialSounds` and
    # `special2Sounds`.
    "WORLD_FLESH_BREAK": ["Blood_Splat_Gib05", "Blood_Splat_Gib10"],
    "WORLD_FLESH_GROW": ["slurp", "slurp_Short", "slurp_ShortHigher"],
    "WORLD_FLESH_GROWN": [*["BoneBreak_Small01"] * 3, "Bone_Break01"],
    # `AssMouthBlock`: `deathSounds`; `AssMouthOrifice`: `enterSound`, `exitSound` and
    # `collapseSound`; `SoundLooper`: `clips`.
    "WORLD_MOUTH_PIPE_BREAK": [f"BF_AlienPipe_Destroy_Block0{i}" for i in range(1, 10)],
    "WORLD_MOUTH_ENTER": ["BF_AlienPipe_Enter"],
    "WORLD_MOUTH_EXIT": ["BF_AlienPipe_Exit"],
    "WORLD_MOUTH_BREAK": ["BF_AlienPipe_Destroy_OUT"],
    "WORLD_MOUTH_PIPE_SUCK": [
        f"BF_AlienPipe_Suckthough_Block0{i}" for i in (3, 2, 4, 5, 1, 6, 7, 8, 9)
    ],
    # `ProctolSpike`: `triggeredSound`, `retractSounds` and `armedSound`.
    "WORLD_BONE_SHOOTS": ["Gun_Holster_Weapon2"],
    "WORLD_BONE_RETREATS": [f"Bone_Break0{i}" for i in (1, 2, 3)],
    "WORLD_BONE_ARMED": ["trapArmed"],
    # `SoundHolder Alien Face Hugger`: `greeting`, `panic`, `special3Sounds`,
    # `specialAttackSounds`, `attackSounds`, `attack2Sounds` and `hitSounds`.
    "WORLD_HUGGER_ALERT": [f"Facehugger Greet{i}" for i in (3, 5, 6, 7)],
    "WORLD_HUGGER_PANIC": [f"Facehugger On Fire{i} Short" for i in (5, 3, 2)],
    "WORLD_HUGGER_WINDUP": [f"Facehugger Alarmed{i}" for i in (2, 3, 4, 1)],
    "WORLD_HUGGER_LEAP": [f"Facehugger Attack{i}" for i in (1, 2, 4, 5, 7)],
    "WORLD_HUGGER_GRAB": [f"Facehugger Suck{i}" for i in (1, 2, 3)],
    "WORLD_HUGGER_DROP": [f"Facehugger Attack{i}" for i in (4, 1, 2)],
    "WORLD_HUGGER_DEATH": [f"Facehugger Death{i}" for i in (6, 4, 3, 1)],
    # `SoundHolder Mook2`: `muffledScreams`.
    "WORLD_MUFFLED_SCREAM": [
        f"Facehugged Terrorist{i}" for i in (14, 15, 16, 17, 18, 19, 1, 2, 3)
    ],
    # `SoundHolder Alien Melter`: `greeting`, `panic`, `special4Sounds`,
    # `dashSounds`, `powerUp`, `specialSounds`, `attack2Sounds` and `hitSounds`.
    "WORLD_MELTER_ALERT": [f"Melter Highpitch Greet{i}" for i in (3, 4, 2, 5, 6, 9, 10)],
    "WORLD_MELTER_PANIC": [
        "Melter Highpitch On Fire1",
        "Melter Highpitch On Fire2",
        "Melter Highpitch On Fire3 Short1",
        "Melter Highpitch On Fire3 Short2",
        "Melter Highpitch On Fire8 SHort1",
        "Melter Highpitch On Fire8 Short2",
    ],
    "WORLD_MELTER_CURL": [f"Melter Highpitch Roll Transform{i}" for i in (2, 4, 5, 8)],
    "WORLD_MELTER_ROLL": [f"Melter Roll{i}" for i in (5, 3, 14, 21, 15, 10, 1)],
    "WORLD_MELTER_THUMP": [f"Melter Highpitch Thump{i}" for i in (2, 3, 4, 5, 6, 9, 11, 14)],
    "WORLD_MELTER_HIT": [f"Melter Highpitch Get Hit{i}" for i in (1, 2, 3, 4, 5, 7, 8, 10)],
    "WORLD_MELTER_DROP": [f"Melter Highpitch Warcry{i}" for i in (5, 4, 7)],
    "WORLD_MELTER_DEATH": [f"Melter Highpitch Death{i}" for i in (5, 9, 3, 12, 13, 11)],
    # `SoundHolder Alien Xenomorph`: `greeting`, `panic`, `attackSounds`,
    # `specialSounds` and `hitSounds`.
    "WORLD_XENO_ALERT": ["Greet8 Short2", "Greet9_Shorter", "CuriousNew5_Short", "CuriousNew4"],
    "WORLD_XENO_PANIC": [f"On Fire{i} Short" for i in (1, 3, 4)],
    "WORLD_XENO_BITE": ["MeatTear3Short", "MeatTear4", "MeatTear2", "MeatTear1"],
    "WORLD_XENO_HIT": [f"Get Hit{i} Short" for i in (2, 3, 4, 6, 7, 8, 10, 11, 13)],
    "WORLD_XENO_DEATH": [f"Death{i} Short" for i in (1, 6, 11, 12)],
    # `SoundHolder Pig`: `panic`, `hitSounds` and `specialAttackSounds`.
    "WORLD_PIG_PANIC": [f"Pig Brief Squeal{i}" for i in range(1, 6)],
    "WORLD_PIG_DEATH": ["Pig Brief Adorable Grunt11"],
    "WORLD_PIG_SQUASH": [f"Punch_Boxing_BodyHit0{i}" for i in (4, 3)],
    # `ScoutMook`: `specialSounds`. `AlarmSystem`: `greeting`. `SwitchAlarm`: `soundEffect`.
    "WORLD_SCOUT_CRY": [
        f"Normal Mook Alerted{i}"
        for i in ("10", "22", "12", "19_Aah", "14_Short", "9", "15_Short", "19_Aah", "19_Aah")
    ],
    "WORLD_SIREN": ["Siren2 Med V2 Low", "Siren2 Med V3 Low"],
    "WORLD_ALARM_SWITCH": ["Menu_Click13"],
    # `SoundHolder Elevator`: `effortSounds` and `hitSounds`; `elevatorMoving`.
    "WORLD_ELEVATOR_START": ["Lift_LargePlatformStart01", "Lift_LargePlatformStart02"],
    "WORLD_ELEVATOR_STOP": ["Lift_LargePlatformStop08", "Lift_LargePlatformStop06_v2"],
    "WORLD_ELEVATOR_LOOP": ["Lift_SmallPlatformLoop02_Low"],
    # `Helicopter`: `helicopterSound` and `hitEffect`.
    "WORLD_HELICOPTER_LOOP": ["Helicopter_Loop03"],
    "WORLD_ROTOR_CUT": ["Blood_Splat_Gib04"],
    "SIG_NEURALISER": ["Neuraliser"],
    "SIG_HOLO_ACTIVATE": ["BF_Snake_Holo_Activate"],
    "SIG_HOLO_TELEPORT": ["BF_Snake_Holo_Teleport"],
    "SIG_MARIACHI_JINGLE": ["Desperabro_-_Band_Jingle_v1-01"],
    "SIG_GUITAR_MELEE": [
        "Desperabro_GuitarMelee_B_01",
        "Desperabro_GuitarMelee_B_02",
        "Desperabro_GuitarMelee_B_03",
        "Desperabro_GuitarMelee_B_04",
    ],
    "SIG_HOLY_WATER_SMASH": [
        "Broffy - Holy water bottle Smash -01",
        "Broffy - Holy water bottle Smash -02",
        "Broffy - Holy water bottle Smash -03",
        "Broffy - Holy water bottle Smash -04",
    ],
    "SIG_BROFFY_RESUSCITATE": ["Broffy_-_Resuscitate"],
    "SIG_AIR_FREEZE": [
        "DemolitionBro_AirFreeze_B_01",
        "DemolitionBro_AirFreeze_B_02",
        "DemolitionBro_AirFreeze_B_03",
        "DemolitionBro_AirFreeze_B_04",
    ],
    "SIG_CHAKRAM_RICOCHET": [
        "Xebro_Chakram_Ricochet_02_Short",
        "Xebro_Chakram_Ricochet_05_Short",
        "Xebro_Chakram_Ricochet_07_Short",
        "Xebro_Chakram_Ricochet_11_Short",
        "Xebro_Chakram_Ricochet_13_Short",
    ],
    "SIG_CHAKRAM_CATCH": ["Xebro_Chakram_Catch_01"],
    "SIG_LASER_BEAM": ["LaserBeam_Loop46_Start1second"],
    "SIG_TANK_CANNON": ["Cannon1", "Cannon2"],
    "SIG_TELEPORT_ZAP": ["LaserRifle_Shot04"],
    "SIG_FOCUS_BREATH": [
        "Burt Brommer Focus Breath (Stereo)",
        "Burt Brommer Focus Breath (Stereo)2",
        "Burt Brommer Focus Breath (Stereo)3",
    ],
    "SIG_DASH_CHARGE_UP": ["ChargeUpShort"],
    # `IndianaBrones`: `attack2Sounds`, `attack4Sounds`, and `ropeStretchSound`.
    "SIG_WHIP_CRACK": ["WhipCrackOnly3_Short", "WhipCrackOnly5", "WhipCrackOnly6"],
    "SIG_WHIP_TIP": [
        "WhipCrackOnly3_Short_Bigger",
        "WhipCrackOnly5_Bigger",
        "WhipCrackOnly6_Bigger",
    ],
    "SIG_WHIP_GRAPPLE": ["BF_IB_Whip_Grapple_stretch"],
    # `HeroTransport`: its `AudioSource` and `stopSound`.
    "WORLD_HERO_TRUCK": ["Truck_Durango_StartLoop3_Short"],
    "WORLD_HERO_TRUCK_STOP": ["DumpTruck_DumpStop"],
    # `ProjectileReturnZone`: `chargeClip` and `releaseClip`.
    "WORLD_RETURN_ZONE": ["ForceField4"],
    "WORLD_RETURN_ZONE_END": ["ForceField4_End4_loud"],
    # `ShellBombardment`.
    "WORLD_SHELL": ["Rocket_Missile_Loop20"],
    # `deathSounds` of `SkullsBlock`.
    "WORLD_SAND_BREAK": [
        "SandBreak14_puff_Soft",
        "SandBreak2_Low_Shorter",
        "SandBreak11_PuffSoft",
        "SandBreak8_Puff_Soft",
        "SandBreak6_Puff_Short",
        "SandBreak4_Shorter_Soft",
        "SandBreak7",
        "SandBreak1_Shorter",
    ],
    # `ZipLine`.
    "WORLD_ZIPLINE": ["zip_Bike_CoastLoop2"],
    # `deathSounds` of `SoundHolder Metal Doodad`.
    "WORLD_METAL_BREAK": [f"MetalBreak{i}" for i in range(1, 6)],
    # `defendSounds` of `SoundHolder Long Grass`, and `longGrassSounds` of the footsteps.
    "WORLD_GRASS_HIT": [f"Foot_Grass_Run{i}" for i in range(17, 20)],
    "WORLD_GRASS_STEP": ["Hit_Leaves02", "Hit_Leaves01"],
    # `confused` of `SoundHolder Mook1` and of the aliens.
    "WORLD_MOOK_CONFUSED": [f"Normal Mook Huh{i}" for i in (1, 6, 15, 8, 11)],
    # `attack2Sounds` of `SoundHolder Mook1` to `Mook3`.
    "WORLD_MOOK_LAUGH": [
        "Normal Mook Laugh5_Quick",
        "Normal Mook Laugh7_Short",
        "Normal Mook Laugh19_Quick",
        "Normal Mook Laugh20_Quick",
        "Normal Mook Laugh15_Quick",
    ],
    "WORLD_HUGGER_CONFUSED": [f"Facehugger Curious{i} Short" for i in (4, 5)],
    "WORLD_MELTER_CONFUSED": [
        "Melter Highpitch Curious1",
        "Melter Highpitch Curious4",
        "Melter Highpitch Curious5 Short2",
        "Melter Highpitch Curious6",
        "Melter Highpitch Curious7 Short2",
        "Melter Highpitch Curious8 Short1",
        "Melter Highpitch Curious9 Short1",
    ],
    "WORLD_XENO_CONFUSED": [
        "Curious7 Shorter",
        "CuriousNew10",
        "CuriousNew12",
        "Curious8 Shorter1",
        "CuriousNew4",
    ],
    "WORLD_BRUTE_CONFUSED": [
        "Question1 Short",
        "Question2 Short",
        "Question3 Short",
        "Question5 sniff",
    ],
    "WORLD_UNDEAD_CONFUSED": [f"Undead Mook Huh{i}" for i in (4, 5, 6, 7, 3)],
    "WORLD_BIG_GUY_CONFUSED": [f"Heavy Mook Huh{i}" for i in (1, 4, 2, 7)],
    "WORLD_GRENADIER_CONFUSED": [
        f"Medium Mook Huh{i}" for i in ("", 2, 3, 4, 5, 6, 7, 8, 9)
    ],
    "WORLD_WARLOCK_CONFUSED": [f"Warlock Huh{i}_Short" for i in (1, 2, 3, 4)],
    "WORLD_BOOMER_CONFUSED": [f"Boomer Huh{i}" for i in (2, 5, 14, 15, 17, 13)],
    "WORLD_HELL_BRUTE_CONFUSED": [
        f"Undead Heavy Mook Huh{i}" for i in (9, 3, 2, 7, 8)
    ],
    "WORLD_DOG_CONFUSED": [f"Sniffing{i}Shorter" for i in (1, 2, 3)],
    "WORLD_HELL_DOG_CONFUSED": [
        "UD Beast Sniffing9_Short2",
        "UD Beast Sniffing9_Short1",
        "UD Beast Sniffing11_Short",
        "UD Beast Sniffing7_Shorter",
    ],
    # `laughSounds`: over a dead hero.
    "WORLD_MOOK_MOCKS": [f"Normal Mook Laugh{i}" for i in (1, 12, 17, 5, 9, 16)],
    "WORLD_SUICIDE_MOCKS": [f"Normal Mook Laugh{i}" for i in (19, 20, 5)],
    "WORLD_UNDEAD_MOCKS": [f"Undead Mook Laugh{i}" for i in (1, 2, 4)],
    "WORLD_BIG_GUY_MOCKS": [f"Heavy Mook Laugh{i}" for i in (1, 2, 3, 4)],
    "WORLD_GRENADIER_MOCKS": [
        f"Medium Mook Laugh{i}" for i in ("", 2, 3, 4, 5, 6, 7)
    ],
    "WORLD_HELL_DOG_MOCKS": [f"UD Beast Laugh{i}" for i in (1, 2, 3, 4, 5)],
    # `specialSounds` of those who run at the hero, and `attackSounds` of the dogs.
    "WORLD_SUICIDE_SCREAM": [
        "Suicide Bomber Charge4",
        "Suicide Bomber Charge3",
        "Suicide Bomber Charge5",
        "Suicide Bomber Charge11_Short",
        "Suicide Bomber Charge12_Short",
        "Suicide Bomber Charge13_Short",
    ],
    "WORLD_SKINLESS_SCREAM": [
        "Normal Mook Alerted10",
        "Normal Mook Alerted22",
        "Normal Mook Alerted12",
        "Normal Mook Alerted19_Aah",
        "Normal Mook Alerted14_Short",
        "Normal Mook Alerted9",
        "Normal Mook Alerted15_Short",
    ],
    "WORLD_DOG_BITE": [
        "MeatTear3Short",
        "MeatTear4",
        "MeatTear2",
        "MeatTear1",
    ],
    "WORLD_HELL_DOG_BITE": ["Undead Beast Munch1", "Undead Beast Munch2"],
    # `throwSounds` of the grenadier, and `deathSounds` of his grenades.
    "WORLD_GRENADIER_THROW": [
        f"Medium Mook Attack Grenade Throw{i}" for i in ("", 2, 3, 4, 5)
    ],
    "WORLD_GRENADE_BLAST": ["Explo_Grenade1", "Explo_Grenade2"],
    # `dizzieSounds`. The undead have those of the bomber.
    "WORLD_MOOK_DIZZY": [f"Normal Mook Stun{i}" for i in range(5, 10)],
    "WORLD_BIG_GUY_DIZZY": [f"Heavy Mook Stun{i}" for i in range(1, 5)],
    "WORLD_HELL_BRUTE_DIZZY": [f"Undead Heavy Mook Stun{i}" for i in (1, 3, 4, 5)],
    "WORLD_BOOMER_DIZZY": [f"Boomer Stun{i}" for i in (2, 5, 4, 3)],
    "WORLD_HELL_DOG_DIZZY": [f"UD Beast Stunned{i}" for i in range(1, 6)],
    "WORLD_LOST_SOUL_DIZZY": [f"Lost Soul Stun{i}" for i in range(1, 5)],
    "WORLD_WARLOCK_DIZZY": [f"Warlock Stun{i}" for i in (8, 7, 6, 5, 1)],
    # `alternateMeleeHitSound` of Bro Dredd, and `zappedSounds` of the enemies.
    "WORLD_TAZER": [
        "Electricity_Hit1_Short",
        "Electricity_Hit1",
        "Electricity_Hit2",
        "Electricity_Hit2_Short",
    ],
    "WORLD_ZAPPED": [
        "Energy_Impact05_SuperShorter2",
        "Energy_Impact05_SuperShorter",
        "Energy_Impact05_SuperShorter4",
        "Sparks2 Short2",
        "Sparks2 Short3",
    ],
    # `chokeSounds` of the enemies, and `deathSounds` of the `TearGasExplosion`.
    "WORLD_CHOKE": ["Bluuh1", "Bluuh2", "Pfft1", "Pfft2", "Spit1", "Spit2", "Spit4"],
    "WORLD_TEAR_GAS": ["Firework02", "Firework03"],
    # `MookArtilleryTruck`: `attackSounds` (`SoundHolder Car`) and `engineSettleClip`.
    "WORLD_ARTILLERY_FIRE": ["Howitzer2_Short", "Howitzer3_v_short", "Howitzer4_v_short"],
    "WORLD_ARTILLERY_UNFOLD": ["Dump_Servo_MultiStop_ShortV3"],
    # `HellCrushingWall`: `SoundHolder Crushing Wall.hitSounds` and `AudioSource`.
    "WORLD_CRUSH_WALL_HIT": [
        "HitLargeMetalSlamStone",
        "HitLargeMetalSlamStoneHuger",
        "HitLargeMetalSlamStoneShort",
        "HitLargeMetalSlamStoneShortHuger",
    ],
    "WORLD_CRUSH_WALL_GRIND": ["Stone_Grind2"],
}

ANNOUNCER_EVENT_FIELDS: dict[str, str] = {
    "ANNOUNCER_CHOOSE_BRO": "chooseYourBro",
    "ANNOUNCER_GO": "go",
    "ANNOUNCER_GO_DESPERATE": "goDesperate",
    "ANNOUNCER_MISSION_FAILED": "missionFailed",
    "ANNOUNCER_MISSION_FAILED_DESPERATE": "missionFailedDesperate",
    "ANNOUNCER_CELEBRATION": "celebration",
    "ANNOUNCER_ENCOURAGEMENT": "encouragement",
    "ANNOUNCER_SATAN_LAUGH": "satanLaugh",
}

# `Sound`: the loop of the surroundings, then the sounds heard in it now and then.
AMBIENCE_FIELDS: dict[str, str] = {
    "AMBIENCE_JUNGLE": "soundholderAmbientJungle",
    "AMBIENCE_CITY": "soundholderAmbientCity",
    "AMBIENCE_BURNING_JUNGLE": "soundholderAmbientJungleBurning",
    "AMBIENCE_ALIEN_CAVE": "soundholderAmbientCaveAlien",
    "AMBIENCE_HELL": "soundholderAmbientHell",
    "AMBIENCE_HELL_FIRE": "soundholderAmbientHellFirey",
    "AMBIENCE_RAIN": "soundholderAmbientRainy",
    "AMBIENCE_HEAVY_RAIN": "soundholderAmbientHeavyRain",
    "AMBIENCE_DESERT": "soundholderAmbientDesert",
}


def slugify(name: str) -> str:
    s = re.sub(r"[^a-zA-Z0-9]+", "_", name.strip()).strip("_").lower()
    return s or "clip"


def resolve_clip_list(src, tree: dict, field: str, limit: int = 8) -> list[str]:
    out: list[str] = []
    seen: set[str] = set()
    for ptr in tree.get(field, []) or []:
        c = E.R.resolve(src, ptr)
        if c is not None and c.type.name == "AudioClip":
            nm = c.peek_name()
            if nm and nm not in seen:
                seen.add(nm)
                out.append(nm)
                if len(out) >= limit:
                    break
    return out


# `HeroController.DoCountDown`.
COUNTDOWN_FIELDS: dict[str, str] = {
    "ANNOUNCER_THREE": "start3",
    "ANNOUNCER_THREE_DESPERATE": "start3Desperate",
    "ANNOUNCER_TWO": "start2",
    "ANNOUNCER_TWO_DESPERATE": "start2Desperate",
    "ANNOUNCER_ONE": "start1",
    "ANNOUNCER_ONE_DESPERATE": "start1Desperate",
}


def find_announcer() -> tuple[object | None, dict]:
    for obj in E.R.env.objects:
        if obj.type.name != "MonoBehaviour":
            continue
        try:
            tt = obj.read_typetree()
        except Exception:
            continue
        if "missionFailed" in tt and "Rambro" in tt and "celebration" in tt:
            return obj, tt
    return None, {}


# The lists of the `SoundHolderFootstep` of the bros, and of the tank of Tank Bro.
FEET_FIELDS: dict[str, str] = {
    **{
        f"FEET_{move.upper()}_{ground.upper()}": f"{field}{ground}Sounds"
        for move, field in (("step", "footStep"), ("jump", "jump"), ("land", "land"))
        for ground in ("Dirt", "Concrete", "Grass", "Bridge", "Metal", "Gunk")
    },
    "FEET_LADDER": "ladderSounds",
    "FEET_WALL_DRAG": "wallDragLoops",
}
TANK_FIELDS: dict[str, str] = {
    "TANK_WINDUP": "jumpMetalSounds",
    "TANK_LIFTOFF": "jumpLiftoffSounds",
    "TANK_LAND": "landMetalSounds",
}
# `SoundHolderVoice`, for `BroBase` only: the bros without a voice are silent.
MOVE_GRUNTS: dict[str, str] = {
    "jump": "jumpGrunt",
    "climb": "climbGrunt",
    "fall": "fallGrunt",
    "backflip": "backflipGrunt",
    "push": "pushBlockGrunt",
}


def feet_clips(prefabs: dict) -> dict[str, list[str]]:
    mb, ct = prefabs[A.BRO_SHEETS[0][0]]
    feet = E.R.resolve(mb, ct["soundHolderFootSteps"])
    sounds = feet.read_typetree()
    out = {name: resolve_clip_list(feet, sounds, f, limit=32) for name, f in FEET_FIELDS.items()}
    for obj in E.R.env.objects:
        if obj.type.name != "MonoBehaviour":
            continue
        try:
            sounds = obj.read_typetree()
        except Exception:
            continue
        # Only the tank has a sound of its lift-off.
        if sounds.get("jumpLiftoffSounds"):
            for name, field in TANK_FIELDS.items():
                out[name] = resolve_clip_list(obj, sounds, field, limit=32)
            return out
    raise RuntimeError("no SoundHolderFootstep of the tank")


def moves_of(mb: object, ct: dict) -> dict:
    """The voice of a bro who jumps, climbs, and pushes, and his knife in a wall."""
    out: dict = {name: [] for name in MOVE_GRUNTS} | {"voice": 0.0, "grunt": 0.0}
    voice = E.R.resolve(mb, ct.get("soundHolderVoice"))
    if voice is not None:
        tree = voice.read_typetree()
        for name, field in MOVE_GRUNTS.items():
            out[name] = resolve_clip_list(voice, tree, field, limit=32)
        out["voice"] = tree["voiceVolumeM"]
        out["grunt"] = tree["voiceGruntVolumeM"]
    feet = E.R.resolve(mb, ct["soundHolderFootSteps"])
    out["knife"] = resolve_clip_list(feet, feet.read_typetree(), "knifeWallSounds", limit=32)
    return out


def ambience_clips() -> dict[str, list[str]]:
    for obj in E.R.env.objects:
        if obj.type.name != "MonoBehaviour":
            continue
        try:
            tree = obj.read_typetree()
        except Exception:
            continue
        # Most scenes keep a `Sound` without its sounds.
        fields = AMBIENCE_FIELDS.values()
        holders = [E.R.resolve(obj, tree[f]) for f in fields if f in tree]
        if len(holders) < len(AMBIENCE_FIELDS) or None in holders:
            continue
        out = {}
        for name, holder in zip(AMBIENCE_FIELDS, holders):
            sounds = holder.read_typetree()
            out[name] = resolve_clip_list(holder, sounds, "background", limit=1)
            out[name] += resolve_clip_list(holder, sounds, "effects", limit=32)
        return out
    raise RuntimeError("no Sound with its sounds of the surroundings")


def main() -> None:
    parser = argparse.ArgumentParser(description="Extract complete Broforce audio bank")
    parser.add_argument("--force", action="store_true", help="Overwrite existing WAV files")
    args = parser.parse_args()

    # Build AudioClip object map across all loaded StreamingAssets.
    clip_objs: dict[str, object] = {}
    for obj in E.R.env.objects:
        if obj.type.name == "AudioClip":
            nm = obj.peek_name()
            if nm and nm not in clip_objs:
                clip_objs[nm] = obj

    prefabs = D.find_prefabs()
    ann_obj, ann_tt = find_announcer()
    if ann_obj is None:
        raise RuntimeError("SoundHolderAnnouncer not found in StreamingAssets")

    # Gather canonical Male (Rambro) & Female (Broffy) SoundHolderVoice fallbacks
    # for the few prefabs (Expendabros 41..=47) whose prefab omits soundHolderVoice.
    def read_voice_bank(body_name: str) -> dict[str, list[str]]:
        mb, ct = prefabs[body_name]
        shv = E.R.resolve(mb, ct.get("soundHolderVoice"))
        if shv is None:
            return {}
        shv_tt = shv.read_typetree()
        return {
            "death": resolve_clip_list(shv, shv_tt, "deaths", limit=4),
            "effort": resolve_clip_list(shv, shv_tt, "effortGrunt", limit=4),
            "yeah": resolve_clip_list(shv, shv_tt, "yeahs", limit=4),
            "melee": resolve_clip_list(shv, shv_tt, "meleeGrunt", limit=4),
            "throw": resolve_clip_list(shv, shv_tt, "throwLightGrunt", limit=4),
            "flex": resolve_clip_list(shv, shv_tt, "flex", limit=4),
        }

    male_voice = read_voice_bank(A.BRO_SHEETS[0][0])
    female_voice = read_voice_bank(A.BRO_SHEETS[39][0])

    # Collect every needed clip name + per-bro structures.
    needed: dict[str, int] = {}
    ordered_clips: list[str] = []

    def intern(names: list[str]) -> list[int]:
        idxs: list[int] = []
        for nm in names:
            if nm not in clip_objs:
                continue
            if nm not in needed:
                needed[nm] = len(ordered_clips)
                ordered_clips.append(nm)
            idx = needed[nm]
            if idx not in idxs:
                idxs.append(idx)
        return idxs

    bro_rows: list[dict[str, list]] = []
    for idx, (body_name, _, _) in enumerate(A.BRO_SHEETS):
        mb, ct = prefabs[body_name]
        sh = E.R.resolve(mb, ct.get("soundHolder"))
        sh_tt = sh.read_typetree() if sh else {}
        voice = read_voice_bank(body_name)
        fallback = female_voice if idx in FEMALE_VOICE_IDS else male_voice

        attack = resolve_clip_list(sh, sh_tt, "attackSounds", limit=5) if sh else []
        special = (
            resolve_clip_list(sh, sh_tt, "specialAttackSounds", limit=4)
            or resolve_clip_list(sh, sh_tt, "specialSounds", limit=4)
            if sh
            else []
        )
        special2 = resolve_clip_list(sh, sh_tt, "special2Sounds", limit=4) if sh else []
        melee = (
            resolve_clip_list(sh, sh_tt, "meleeHitSound", limit=4)
            or voice.get("melee")
            or fallback.get("melee", [])
            if sh
            else fallback.get("melee", [])
        )
        miss = resolve_clip_list(sh, sh_tt, "missSounds", limit=4) if sh else []
        dash = resolve_clip_list(sh, sh_tt, "dashSounds", limit=4) if sh else []
        throw = (
            resolve_clip_list(sh, sh_tt, "throwSounds", limit=4)
            or voice.get("throw")
            or fallback.get("throw", [])
            if sh
            else fallback.get("throw", [])
        )
        defend = resolve_clip_list(sh, sh_tt, "defendSounds", limit=4) if sh else []
        death = voice.get("death") or fallback.get("death", [])
        effort = voice.get("effort") or fallback.get("effort", [])
        yeah = voice.get("yeah") or fallback.get("yeah", [])
        flex = voice.get("flex") or fallback.get("flex", [])

        if idx in ANNOUNCER_FIELDS:
            ann_names = resolve_clip_list(ann_obj, ann_tt, ANNOUNCER_FIELDS[idx], limit=6)
        else:
            ann_names = ANNOUNCER_DIRECT_CLIPS.get(idx, [])

        bro_rows.append(
            {
                "attack": intern(attack),
                "special": intern(special),
                "special2": intern(special2),
                "melee": intern(melee),
                "miss": intern(miss),
                "dash": intern(dash),
                "throw": intern(throw),
                "defend": intern(defend),
                "death": intern(death),
                "effort": intern(effort),
                "yeah": intern(yeah),
                "flex": flex,
                "announcer": intern(ann_names),
            }
        )

    event_banks: dict[str, list[int]] = {}
    for const_name, field in ANNOUNCER_EVENT_FIELDS.items():
        event_banks[const_name] = intern(resolve_clip_list(ann_obj, ann_tt, field, limit=12))
    for const_name, names in EXTRA_BANKS.items():
        event_banks[const_name] = intern(names)
    for const_name, names in ambience_clips().items():
        event_banks[const_name] = intern(names)

    for row in bro_rows:
        row["flex"] = intern(row["flex"])

    for const_name, field in COUNTDOWN_FIELDS.items():
        event_banks[const_name] = intern(resolve_clip_list(ann_obj, ann_tt, field))

    for const_name, names in feet_clips(prefabs).items():
        event_banks[const_name] = intern(names)
    for (body_name, _, _), row in zip(A.BRO_SHEETS, bro_rows):
        moves = moves_of(*prefabs[body_name])
        row |= {name: intern(clips) for name, clips in moves.items() if isinstance(clips, list)}
        row |= {name: round(moves[name], 3) for name in ("voice", "grunt")}

    # Extract deduplicated WAVs into assets/local/audio/bank/<slug>.wav.
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    used_slugs: dict[str, str] = {}
    clip_paths: list[str] = []
    written = 0
    reused = 0
    for nm in ordered_clips:
        base = slugify(nm)
        slug = base
        n = 2
        while slug in used_slugs and used_slugs[slug] != nm:
            slug = f"{base}_{n}"
            n += 1
        used_slugs[slug] = nm
        rel = f"local/audio/bank/{slug}.wav"
        out_path = OUT_DIR / f"{slug}.wav"
        clip_paths.append(rel)
        if out_path.exists() and out_path.stat().st_size > 0 and not args.force:
            reused += 1
            continue
        d = clip_objs[nm].read()
        samples = d.samples
        if not samples:
            raise RuntimeError(f"AudioClip {nm!r} decoded to empty samples")
        out_path.write_bytes(next(iter(samples.values())))
        written += 1

    # Emit generated Rust table src/assets/bro_audio.rs.
    def fmt_slice(idxs: list[int]) -> str:
        return "&[" + ", ".join(str(i) for i in idxs) + "]"

    lines: list[str] = [
        "//! Generated by `scripts/extract_audio_bank.py`. Do not edit by hand.",
        "",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct BroSoundDef {",
        "    pub attack: &'static [u16],",
        "    pub special: &'static [u16],",
        "    pub special2: &'static [u16],",
        "    pub melee: &'static [u16],",
        "    pub miss: &'static [u16],",
        "    pub dash: &'static [u16],",
        "    pub throw: &'static [u16],",
        "    pub defend: &'static [u16],",
        "    pub death: &'static [u16],",
        "    pub effort: &'static [u16],",
        "    pub yeah: &'static [u16],",
        "    pub flex: &'static [u16],",
        "    pub announcer: &'static [u16],",
        "    pub jump: &'static [u16],",
        "    pub climb: &'static [u16],",
        "    pub fall: &'static [u16],",
        "    pub backflip: &'static [u16],",
        "    pub push: &'static [u16],",
        "    pub knife: &'static [u16],",
        "    /// `voiceVolumeM` and `voiceGruntVolumeM`.",
        "    pub voice: f32,",
        "    pub grunt: f32,",
        "}",
        "",
        "pub const ALL_CLIPS: &[&str] = &[",
    ]
    for rel in clip_paths:
        lines.append(f'    "{rel}",')
    lines.append("];")
    lines.append("")
    lines.append("pub const BRO_AUDIO: [BroSoundDef; 48] = [")
    for idx, row in enumerate(bro_rows):
        lines.append(f"    // id = {idx}")
        lines.append("    BroSoundDef {")
        for field in (
            "attack",
            "special",
            "special2",
            "melee",
            "miss",
            "dash",
            "throw",
            "defend",
            "death",
            "effort",
            "yeah",
            "flex",
            "announcer",
            "jump",
            "climb",
            "fall",
            "backflip",
            "push",
            "knife",
        ):
            lines.append(f"        {field}: {fmt_slice(row[field])},")
        lines += [f"        {field}: {row[field]}," for field in ("voice", "grunt")]
        lines.append("    },")
    lines.append("];")
    lines.append("")
    for const_name in sorted(event_banks):
        lines.append(f"pub const {const_name}: &[u16] = {fmt_slice(event_banks[const_name])};")
    lines.append("")

    RS_OUT.write_text("\n".join(lines))
    empty_ann = [i for i, r in enumerate(bro_rows) if not r["announcer"]]
    print(
        f"Extracted {len(clip_paths)} unique WAVs ({written} written, {reused} cached) -> {OUT_DIR}"
    )
    print(f"Wrote {RS_OUT} (48 bros, empty announcer ids: {empty_ann})")


if __name__ == "__main__":
    main()
