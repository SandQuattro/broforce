#!/usr/bin/env python3
"""
Extracts shared VFX/HUD/menu/campaign sprites and original WAV audio clips from
a user's locally installed copy of Broforce.app into `assets/local/`.

Prefab-driven terrain, bro sheets, and level data are handled by the sibling
extractors (`extract_level1_prefabs.py`, `extract_campaigns.py`,
`extract_rambro_prefabs.py`, `extract_bro_defs.py`, `extract_terrain_prefabs.py`).

`assets/local/` is gitignored so copyrighted original assets are never committed
to the repository.

Usage:
    uv run --with UnityPy --with Pillow python3 scripts/extract_broforce_assets.py
    uv run --with UnityPy --with Pillow python3 scripts/extract_broforce_assets.py --app /Applications/Broforce.app
"""

from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path

import UnityPy
from PIL import Image

DEFAULT_APP = "/Applications/Broforce.app"
OUT_ROOT = Path(__file__).resolve().parent.parent / "assets" / "local"
MAGIC = b"BRGA"

# Exact 48 BroType slots in enum order ->
# (body_anim_texture, gun_anim_texture_or_None, avatar_texture_or_None)
BRO_SHEETS: list[tuple[str, str | None, str | None]] = [
    ("RAMBO_anim", "RAMBRO_gun_anim", "avatar_rambo 1"),                      # 0  Rambro
    ("BROMMANDO_anim", "BROMMANDO_gun_anim", "avatar_commando"),              # 1  Brommando
    ("BABROACUS_anim", "BABROACUS_gun_anim", None),                           # 2  Broracus
    ("CHUCKBRO_anim", "CHUCKBRO_gun_anim", None),                             # 3  Brodell
    ("BROCEWILLIS_anim", "BROCEWILLIS_gun_anim", None),                       # 4  BroHard
    ("MCBROVER_anim", "MCBROVER_gun_anim", None),                             # 5  MacBrover
    ("BLADE_anim", "BLADE_gun_anim", None),                                   # 6  Brade
    ("BRODREAD_anim", "BRODREAD_gun_anim", None),                             # 7  BroDredd
    ("BRONONAMOUS_anim", "BRONONAMOUS_gun_anim", "avatar_willsmith"),         # 8  BroInBlack
    ("SNAKEBROSKIN_anim", "SNAKEBROSKIN_gun_anim", None),                     # 9  Snake
    ("brominator_anim", "brominator_gun_anim", "avatar_brominator"),          # 10 Brominator
    ("BROBOCOP_anim", "BROBOCOP_gun_anim", None),                             # 11 Brobocop
    ("indiannabrones_anim", "indiannabrones_gun_anim", None),                 # 12 Indiana
    ("ash_brolliams_anim", "ash_brolliams_gun_anim", None),                   # 13 Ash
    ("neobro_anim", "neobro_gun_anim", None),                                 # 14 Anderbro
    ("boondockbro_connor_anim", "boondockbro_leeroy_gun_anim", "avatar_boondockbro1"),  # 15 Boondock
    ("Brochete_anim", "Brochete_Gun_anim", None),                             # 16 Brochete
    ("BRONAN_anim", "BRONAN_gun_anim 1", None),                               # 17 Bronan
    ("Ripbro_Anim", "Ellen Ripbro Gun Anim", None),                           # 18 Ripbro
    ("Time Bro Van Damme Anim", "Time Bro Van Damme Gun Anim", None),         # 19 TimeBro
    ("Broniversal Soldier Anim", "Broniversal Soldier Gun Anim", None),       # 20 Broniversal
    ("Col James Brodock anim", "Col James Broddock gun_anim", None),          # 21 Broddock
    ("CherryBroling Anim", "CherryBroling Gun Anim", None),                   # 22 Cherry
    ("BroMax_anim", "BroMax_gun_anim", None),                                 # 23 BroMax
    ("TheBrode_anim", "TheBrode_gun_anim", None),                             # 24 TheBrode
    ("00Bro7_anim", "00Bro7_Gun_anim", None),                                 # 25 DoubleBroSeven
    ("Predabro_anim", "Predabro_gun_anim", None),                             # 26 Brodator
    ("Brocketeer_anim", "Brocketeer_gun_anim", None),                         # 27 Brocketeer
    ("BROVEHEART_anim", "BROVEHEART_gun_anim", None),                         # 28 Broheart
    ("The Brofessional_anim", "The Brofessional gun_anim", None),             # 29 Brofessional
    ("Broden_anim", "Broden_gun_anim", None),                                 # 30 Broden
    ("The Brolander_anim", "The Brolander_gun_anim", None),                   # 31 Brolander
    ("DirtyHarry_anim", "DirtyHarry_Gun_anim", None),                         # 32 DirtyBrory
    ("TANKBRO_ANIM", "TankBro_gun_anim", None),                               # 33 TankBro
    ("BroLee_anim", "BroLee_gun_anim", None),                                 # 34 BroLee
    ("Xebro_anim", "Xebro_gun_anim", None),                                   # 35 Xebro
    ("DemolitionBro_anim", "DemolitionBro_gun_anim", "avatar_DemolitionBro"), # 36 DemolitionBro
    ("BroGummer_anim", "BroGummer_gun_anim", "avatar_BroGummer"),             # 37 BurtBrommer
    ("BrondleFly_anim", "BrondleFly_gun_anim", None),                         # 38 SethBrondle
    ("Broffy_animFlex", "Broffy_gun_anim", "avatar_Broffy"),                  # 39 Broffy
    ("Desperabro_anim", "Desperabro_gun_anim", "avatar_Desperabro"),          # 40 Desperabro
    ("BroneyRoss_anim", "BroneyRoss_gun_anim", None),                         # 41 BroneyRoss
    ("LeeBroxmass_anim", "LeeBroxmass_gun_anim", None),                       # 42 LeeBroxmas
    ("BronnarJensen_anim", "BronnarJensen_gun_anim", None),                   # 43 BronnarJensen
    ("HaleTheBro_anim", "HaleTheBro_gun_anim", None),                         # 44 BroCaesar
    ("Broc_anim", "Broc_gun_anim", None),                                     # 45 BroctorDeath
    ("TollBroad_anim", "TollBroad_gun_anim", None),                           # 46 TollBroad
    ("TrentBroser_anim", "TrentBroser_gun_anim", None),                       # 47 TrentBroser
]


def save_rgba(rel_path: str, img: Image.Image) -> None:
    rgba = img.convert("RGBA")
    w, h = rgba.size
    out = OUT_ROOT / rel_path
    out.parent.mkdir(parents=True, exist_ok=True)
    with open(out, "wb") as f:
        f.write(MAGIC)
        f.write(struct.pack("<II", w, h))
        f.write(rgba.tobytes("raw", "RGBA"))


def extract_shared_textures(app_path: Path) -> None:
    """Extract HUD rescue icons, extra VFX sheets, grenade, and campaign extras."""
    bundle = (
        app_path
        / "Contents"
        / "Resources"
        / "Data"
        / "StreamingAssets"
        / "sharedtextures.assetbundle"
    )
    if not bundle.exists():
        sys.exit(f"ERROR: Could not find Broforce bundle at {bundle}")

    wanted_direct: dict[str, str] = {
        "BloodRed": "vfx/blood_drop.rgba",
        "HuD_savelife+1": "props/hud_savelife_plus1.rgba",
        "HUD_savelifecircle": "props/hud_savelife_circle.rgba",
        "Boulder Large Gibs": "vfx/boulder_gibs.rgba",
        "Noisy Cricket Beam": "vfx/noisy_beam.rgba",
        "Noisy Cricket Ball": "vfx/noisy_ball.rgba",
        "flame_blue": "vfx/flame_blue.rgba",
        "SparkBitBlueFire": "vfx/spark_blue_1.rgba",
        "SparkBitBlueFire 2": "vfx/spark_blue_2.rgba",
        "SparkBitFire": "vfx/spark_fire_1.rgba",
        "SparkBitFire2": "vfx/spark_fire_2.rgba",
        "FlameWallTestFlame7": "vfx/flame_wall_1.rgba",
        "FlameWallTestFlame4rendered": "vfx/flame_wall_2.rgba",
        "FlameWallTestFlame5": "vfx/flame_wall_3.rgba",
        "brobocop_targeting": "vfx/brobocop_targeting.rgba",
        "grenadegLOW": "vfx/grenade_glow.rgba",
        "FlashBangGlow": "vfx/flashbang_glow.rgba",
        "Tear Gas Puff Foreground": "vfx/tear_gas_light.rgba",
        "Tear Gas Puff Background": "vfx/tear_gas_dark.rgba",
        "Hologram BG": "vfx/hologram_bg.rgba",
        "puff_ReviveBlast": "vfx/revive_blast.rgba",
        "DemolitionSpecialSpread": "vfx/demolition_freeze_puff.rgba",
        "TargettingWaveEffect": "vfx/targetting_wave.rgba",
        "boondockbro_murphy_anim": "bros/15_murphy_body.rgba",
        "boondockbro_leeroy_gun_anim": "bros/15_connolly_gun.rgba",
        "mook_tank_rhinocannon": "enemies/mook_tank_rhinocannon.rgba",
        "Snake_anim": "enemies/snake.rgba",
        "mook Jetpack_anim Bazooka": "enemies/mook_jetpack_bazooka.rgba",
        "Agent_Anim": "enemies/agent.rgba",
        "WaterPool": "vfx/water_pool.rgba",
    }
    wanted_special = {"MachineGunShell", "grenade"}

    env = UnityPy.load(str(bundle))
    found_direct: set[str] = set()
    found_special: set[str] = set()
    for obj in env.objects:
        if obj.type.name != "Texture2D":
            continue
        name = obj.peek_name()
        if name in wanted_direct and name not in found_direct:
            save_rgba(wanted_direct[name], obj.read().image.convert("RGBA"))
            found_direct.add(name)
        elif name == "MachineGunShell" and name not in found_special:
            raw = obj.read().image.convert("RGBA")
            sbb = raw.getbbox() or (2, 3, 6, 5)
            save_rgba("vfx/shell_casing.rgba", raw.crop(sbb))
            found_special.add(name)
        elif name == "grenade" and name not in found_special:
            raw = obj.read().image.convert("RGBA")
            save_rgba("proj/grenade.rgba", raw.crop((2, 2, 14, 14)))
            found_special.add(name)
        if len(found_direct) == len(wanted_direct) and found_special == wanted_special:
            break

    missing = (set(wanted_direct) - found_direct) | (wanted_special - found_special)
    if missing:
        print(f"WARNING: missing sharedtextures: {sorted(missing)}")


AUDIO_FROM_SHAREDSOUNDS: dict[str, str] = {
    "audio/flight_engine.wav": "Helicopter_Loop03",
    "audio/rifle.wav": "Assault_Rifle_Super_Quick1",
    "audio/shotgun.wav": "Shotgun_Shot01_ShortLoudLow",
    "audio/rocket.wav": "RocketLauncher_Shot35_Short_Punchy",
    "audio/noisy_cricket.wav": "Gun_AssaultRifle_PowerShot1_BASS2_Cricket",
    "audio/minigun_windup.wav": "MinigunWindup2",
    "audio/minigun_winddown.wav": "MiniGunWindown",
    "audio/brobocop_charge.wav": "AmmoLoading9",
    "audio/brobocop_charge_ready.wav": "AmmoLoadingFinish1",
    "audio/target_beep.wav": "beep",
    "audio/target_lock.wav": "beepTriple",
    "audio/whip.wav": "WhipCrackOnly5_Big",
    "audio/magnum.wav": "Magnum44_1",
    "audio/chainsaw.wav": "chainsaw_fulltilt",
    "audio/reload.wav": "Gun_Reload_Weapon02_Short_delay",
    "audio/sword_slash.wav": "Sword Whip 01",
    "audio/electric.wav": "Electricity_Hit1_Short",
    "audio/cannon.wav": "Cannon1",
    "audio/sniper.wav": "Gun_SniperRifle_Shot01_Deep",
    "audio/jetpack.wav": "FlameThrower_Shot_Jetpack",
    "audio/flame.wav": "FlameThrower_ShotBurst3_Shorter",
    "audio/explosion.wav": "ExplosionBig1_Slow_Short_Violent",
    "audio/jump.wav": "Foot_Dirt2_BootJump3_short",
    "audio/melee.wav": "DM Stab1",
    "audio/alert.wav": "Medium Mook Huh",
    "audio/rescue.wav": "Yeah",
    "audio/checkpoint.wav": "BF_Checkpoint",
    "audio/hurt.wav": "ARNIE_PAIN",
    "audio/victory.wav": "End Level Sting FINAL HQ",
    "audio/mook_death.wav": "Medium Mook Death",
    "audio/gib_splat.wav": "Blood_Splat_Gib01_Short",
    "audio/tile_break_dirt.wav": "SandBreak6_Puff_Short",
    "audio/tile_break_wood.wav": "Hit_SwordStabWood_Rumble1_Short",
    "audio/tile_break_stone.wav": "BrounceStone3_Metal2_Short",
    "audio/satan_laugh.wav": "Beefy Satan Laugh2",
    "audio/satan_death.wav": "Beefy Satan Death1",
    "audio/music_action.wav": "Blue Sky Level Music (High Intensity)",
    "audio/music_boss.wav": "ExpendaBros - Level Music (High Intensity)",
    "audio/music_hell_pulse.wav": "Satan",
    "audio/music_star_spangled.wav": "Star Spangled Banner",
}

AUDIO_FROM_MENUS: dict[str, str] = {
    "audio/music_menu.wav": "Broforce Menu Music",
}

# Music of the fight with Beefy Satan: `BossMusicType.Hell` and the
# `OminousMusicType`s `SatanicChant` and `ChasedInHell`.
AUDIO_FROM_MAIN: dict[str, str] = {
    "audio/music_satan.wav": "Boss Fight FOXTROT (High Intensity)",
    "audio/music_satan_chant.wav": "Helicockter",
    "audio/music_hell_chase.wav": "Chase Scene",
    "audio/music_mech_pulse.wav": "Goliath",
    "audio/music_soldier_pulse.wav": "Dolph",
    "audio/music_alien.wav": "Alien - High Intensity (LOOP)",
    "audio/music_alien_creepy.wav": "Firstwurm",
    "audio/music_alien_pulse.wav": "Alien Pulse",
    "audio/music_alien_boss.wav": "Alien - Boss Fight (TO USE)",
    "audio/music_swiss_army_pulse.wav": "Swiss Army",
    "audio/music_forest_boss.wav": "Boss Fight ALPHA - Full",
    "audio/music_war_pulse.wav": "Heavy",
    "audio/music_desert.wav": "Desert High Intensity (Master)",
    "audio/music_muscle_temple_pulse.wav": "Muscle Temple (Master)",
    "audio/music_desert_boss.wav": "Boss Fight DELTA - Full",
}

AUDIO_FROM_THEMEHOLDERS: dict[str, str] = {
    "audio/heart_beat.wav": "BF_Cinematic_HeartOfTheHive_HeartBeat_Faster",
}

# `MissionScreenVietnam` and the other flights to a territory.
AUDIO_FROM_MISSIONS: dict[str, str] = {
    "audio/music_flight.wav": "135_full_power-trailer-percussion_0072",
}


def extract_audio_from_bundle(bundle_path: Path, mapping: dict[str, str]) -> int:
    if not bundle_path.exists():
        print(f"WARNING: {bundle_path} not found; skipping audio extraction")
        return 0
    wanted = {clip_name: rel_path for rel_path, clip_name in mapping.items()}
    env = UnityPy.load(str(bundle_path))
    written = 0
    for obj in env.objects:
        if obj.type.name != "AudioClip":
            continue
        d = obj.read()
        name = getattr(d, "m_Name", None)
        if name not in wanted:
            continue
        rel_path = wanted.pop(name)
        samples = d.samples
        if not samples:
            print(f"WARNING: AudioClip {name} decoded to empty samples")
            continue
        wav_bytes = next(iter(samples.values()))
        out = OUT_ROOT / rel_path
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(wav_bytes)
        written += 1
        if not wanted:
            break
    if wanted:
        print(f"WARNING: Missing AudioClips in {bundle_path.name}: {sorted(wanted.keys())}")
    return written


def extract_audio(app_path: Path) -> None:
    sa = app_path / "Contents" / "Resources" / "Data" / "StreamingAssets"
    n1 = extract_audio_from_bundle(sa / "sharedsounds.assetbundle", AUDIO_FROM_SHAREDSOUNDS)
    n2 = extract_audio_from_bundle(sa / "scenesmenus.assetbundle", AUDIO_FROM_MENUS)
    n3 = extract_audio_from_bundle(sa / "scenesmain.assetbundle", AUDIO_FROM_MAIN)
    n4 = extract_audio_from_bundle(sa / "scenesmissions.assetbundle", AUDIO_FROM_MISSIONS)
    n5 = extract_audio_from_bundle(sa / "themeholders.assetbundle", AUDIO_FROM_THEMEHOLDERS)
    total = sum(
        map(
            len,
            (
                AUDIO_FROM_SHAREDSOUNDS,
                AUDIO_FROM_MENUS,
                AUDIO_FROM_MAIN,
                AUDIO_FROM_MISSIONS,
                AUDIO_FROM_THEMEHOLDERS,
            ),
        )
    )
    print(
        f"Extracted {n1 + n2 + n3 + n4 + n5}/{total} "
        f"original Broforce WAVs -> {OUT_ROOT / 'audio'}"
    )


# `FlickerFader.flickerTextures` of an effect prefab, joined into one sheet.
FLICKER_STRIPS: dict[str, list[str]] = {
    "vfx/puff.rgba": [f"firePuff{i}" for i in range(4)],
    "vfx/puff_large.rgba": [f"firePuff{i}_Large" for i in range(5)],
}


def extract_flicker_strips(env: UnityPy.Environment) -> None:
    """Join the textures of `FlickerFader` effects into horizontal sheets."""
    names = {name for strip in FLICKER_STRIPS.values() for name in strip}
    frames: dict[str, Image.Image] = {}
    for obj in env.objects:
        if obj.type.name == "Texture2D" and obj.peek_name() in names - frames.keys():
            frames[obj.peek_name()] = obj.read().image.convert("RGBA")
    if missing := names - frames.keys():
        sys.exit(f"ERROR: missing FlickerFader textures: {sorted(missing)}")
    for rel, strip in FLICKER_STRIPS.items():
        w, h = frames[strip[0]].size
        sheet = Image.new("RGBA", (w * len(strip), h))
        for i, name in enumerate(strip):
            sheet.paste(frames[name], (i * w, 0))
        save_rgba(rel, sheet)


def extract_extra_scene_vfx(app_path: Path) -> None:
    """Extract flame, spark, gib, menu, swipe, and multi-level campaign sprites."""
    sa = app_path / "Contents" / "Resources" / "Data" / "StreamingAssets"
    menus_bundle = sa / "scenesmenus.assetbundle"
    if menus_bundle.exists():
        env = UnityPy.load(str(menus_bundle))
        for obj in env.objects:
            if obj.type.name == "Texture2D" and obj.peek_name() == "MenuLogoAnimation":
                img = obj.read().image.convert("RGBA")
                save_rgba("props/menu_logo.rgba", img.crop((984, 1704, 1250, 1842)))
                break

    # Scene VFX, menu/cutscene overlays, and multi-level campaign sprites across StreamingAssets.
    want = {
        "FlamePuff1": ("vfx/flame_puff.rgba", None),
        "FleshBitSmall1": ("vfx/flesh_bit_1.rgba", None),
        "FleshBitSmall2": ("vfx/flesh_bit_2.rgba", None),
        "FleshBitMedium1": ("vfx/flesh_bit_med.rgba", None),
        "SparkBit 1": ("vfx/spark_particle.rgba", None),
        "flagShadows": ("cutscenes/flag_shadows.rgba", None),
        "Letterbox2": ("cutscenes/letterbox.rgba", None),
        "BlackTriangleSwipeHorizontal": ("props/swipe_horizontal.rgba", None),
        "USFlagTexture": ("props/menu_flag.rgba", None),
        "mookSuicide_anim": ("props/mook_suicide.rgba", None),
        "mookSuicidebig_anim": ("props/mook_suicide_big.rgba", None),
        "mookbig_anim": ("props/mook_big.rgba", None),
        "mookbig_gun_anim": ("props/mook_big_gun.rgba", None),
        "mookGeneral_anim": ("props/mook_general.rgba", None),
        "mookDog_anim": ("props/mook_dog.rgba", None),
        "mook_shield_anim": ("props/mook_shield.rgba", None),
        "mookScout_anim": ("props/mook_scout.rgba", None),
        "mookScoutDisarmed_anim": ("props/mook_scout_disarmed.rgba", None),
        "rambroface": ("props/rambro_face.rgba", None),
        "mook_grenador2_anim": ("props/mook_grenadier.rgba", None),
        "mookBazooka_anim": ("props/mook_bazooka.rgba", None),
        "mookBazooka_gun_anim": ("props/mook_bazooka_gun.rgba", None),
        "mook Jetpack_anim": ("props/mook_jetpack.rgba", None),
        "missile Bazooka": ("props/enemy_rocket.rgba", None),
        "mook_tank_chassis": ("props/mook_tank_chassis.rgba", None),
        "mook_tank_missileturrert": ("props/mook_tank_rocket_turret.rgba", None),
        "mook_tank_missilebarrel": ("props/mook_tank_rocket_hole.rgba", None),
        "mook_tank_mookcannon": ("props/mook_tank_launcher_turret.rgba", None),
        "ZiplinePoint": ("props/zipline_point.rgba", None),
        "MookTruck": ("props/mook_truck.rgba", None),
        "MookDumpTruck": ("props/mook_dump_truck.rgba", None),
        "mook_Gun_Placement": ("props/mook_gun_placement.rgba", None),
        "mook_GunPlacement_Gun": ("props/mook_gun_placement_gun.rgba", None),
        "mook_Kopter_Chasis": ("props/mook_kopter_chassis.rgba", None),
        "LandMine": ("props/land_mine.rgba", None),
        "MineSign": ("props/mine_sign.rgba", None),
        "SpikesBehind": ("props/spikes.rgba", None),
        "Spikes Infront": ("props/spikes_front.rgba", None),
        "SpikesHellBehind": ("props/hell_spikes.rgba", None),
        "SpikesHellInfront": ("props/hell_spikes_front.rgba", None),
        "Rolling Boulder": ("props/rolling_boulder.rgba", (0, 0, 1152, 48)),
        "door": ("props/door_jungle.rgba", None),
        "door Desert": ("props/door_desert.rgba", None),
        "door Urban": ("props/door_urban.rgba", None),
        "Parachute": ("props/mook_parachute.rgba", None),
        "fallingblock": ("props/falling_block.rgba", None),
        "propaneTankl": ("props/propane_barrel.rgba", (0, 32, 16, 64)),
        "Gazibo": ("props/roof_block.rgba", (64, 16, 80, 32)),
        "Steel": ("props/steel_block.rgba", (0, 0, 16, 16)),
        "Whip": ("props/indiana_whip_rope.rgba", None),
        "GreenBallSuckBigger BlackWhite": ("props/anderbro_return_zone.rgba", None),
        "white BallBeam": ("props/neuraliser_beam.rgba", None),
        "puff_WarningRed Bigger": ("vfx/red_warning.rgba", None),
        "puff_WarningRed Diamond Huge (shrink) Darken": ("vfx/red_warning_diamond.rgba", None),
        "grenadeEvilSmall": ("vfx/evil_grenade.rgba", None),
        "grenadeEvilSmall Glow": ("vfx/evil_grenade_glow.rgba", None),
        "WhiteBallsExplosion": ("vfx/flashbang_puff.rgba", None),
        "WhiteBallPopBig": ("vfx/white_flash.rgba", None),
        "Electric Shock 1": ("vfx/electric_shock_1.rgba", None),
        "Electric Shock 2": ("vfx/electric_shock_2.rgba", None),
        "Electric Shock 3": ("vfx/electric_shock_3.rgba", None),
        "DirtBitSmall": ("vfx/dirt_bit_1.rgba", None),
        "DirtBitSmall2": ("vfx/dirt_bit_2.rgba", None),
        "DirtBitSmall3": ("vfx/dirt_bit_dot.rgba", None),
        "PlumePuffAnim": ("vfx/plume_puff.rgba", None),
        "poof1": ("vfx/foot_poof_1.rgba", None),
        "poof2": ("vfx/foot_poof_2.rgba", None),
        "poof3": ("vfx/foot_poof_3.rgba", None),
        "JumpPoofCentre": ("vfx/jump_poof.rgba", None),
        "LandPoofCentre4": ("vfx/land_poof.rgba", None),
        "DashPoof1": ("vfx/dash_poof.rgba", None),
        "WhiteBallDashPoof": ("vfx/air_dash_poof.rgba", None),
    }
    env_all = UnityPy.load(str(sa))
    for obj in env_all.objects:
        if obj.type.name != "Texture2D":
            continue
        nm = obj.peek_name()
        if nm in want:
            rel, box = want.pop(nm)
            img = obj.read().image.convert("RGBA")
            if box is not None:
                img = img.crop(box)
            save_rgba(rel, img)
            if not want:
                break
    if want:
        print(f"WARNING: missing scene/campaign extras: {sorted(want)}")
    extract_flicker_strips(env_all)


def main() -> None:
    parser = argparse.ArgumentParser(description="Extract local Broforce assets into assets/local/")
    parser.add_argument("--app", default=DEFAULT_APP, help="Path to Broforce.app")
    args = parser.parse_args()

    app_path = Path(args.app)
    extract_shared_textures(app_path)
    extract_extra_scene_vfx(app_path)
    extract_audio(app_path)

    total = sum(1 for _ in OUT_ROOT.rglob("*.rgba"))
    wavs = sum(1 for _ in (OUT_ROOT / "audio").glob("*.wav")) if (OUT_ROOT / "audio").exists() else 0
    print(f"Done! {total} sprites and {wavs} audio WAVs present in {OUT_ROOT}")


if __name__ == "__main__":
    main()
