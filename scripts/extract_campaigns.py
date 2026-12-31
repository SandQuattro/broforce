#!/usr/bin/env python3
"""
Lossless binary deserializer for Broforce `Campaign` / `MapData` TextAssets
(ported 1-to-1 from `Campaign.Deserialize`, `MapData.Deserialize`,
`TriggerInfo.Deserialize`, and `DoodadInfo.Deserialize` in `Assembly-CSharp.dll`).

Extracts all 4 missions of `WM_Intro(mouse)` (`Level1a`, `Level1`, `Level2b`,
`Level2`) into `assets/local/levels/*.full` with full `RAWFG`, `RAWBG`,
`DOODAD`, `META` (theme, spawn mode, probabilities), and `TRIGGER` / `ACTION`
records so the Rust engine can load and play multiple missions seamlessly.

Usage:
    uv run --with UnityPy python3 scripts/extract_campaigns.py
"""

from __future__ import annotations

import json
import struct
import sys
from pathlib import Path

import UnityPy

sys.path.insert(0, str(Path(__file__).resolve().parent))
import nrbf  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "local"
STREAMING = Path("/Applications/Broforce.app/Contents/Resources/Data/StreamingAssets")
MAGIC_BINARY_V1 = nrbf.MAGIC_BINARY_V1
MAGIC_BINARY_V2 = 2424244810

DOODAD_NAMES = {
    0: "Empty",
    1: "Cage",
    2: "CageEmpty",
    3: "CheckPoint",
    4: "PureEvil",
    5: "Mook",
    6: "Alien",
    7: "Vehicle",
    8: "Animal",
    9: "Miniboss",
    10: "MookDoor",
    11: "OutdoorDoodad",
    12: "IndoorDoodad",
    13: "TreeBushes",
    14: "Tree",
    15: "Parallax3",
    16: "Parallax2",
    17: "Parallax1",
    18: "Cloud",
    19: "TreeBackground",
    20: "TreeBushBackground",
    21: "Trap",
    22: "Fence",
    23: "Pole",
    24: "Switch",
    25: "Alarm",
    26: "Door",
    27: "Scaffolding",
    28: "ScaffoldingBackground",
    29: "HangingDoodads",
    30: "TerrainRotators",
    31: "WaterSource",
    32: "VerticalCheckPoint",
    33: "HorizontalCheckPoint",
    34: "HiddenExplosives",
    35: "SpawnPoint",
    36: "CheckPointRunHorizontal",
    37: "CheckPointRunVertical",
    38: "CheckPointRunDescent",
    39: "Signpost",
    40: "PureEvilDecor",
    41: "TreeFoliageBackground",
    42: "Villager",
    43: "Zipline",
    44: "AlienGiantSandWorm",
    45: "AlienSpawner",
    46: "Crate",
    47: "WallOfGuns",
    48: "Elevator",
    49: "ExpendabrosBoss",
    50: "BackgroundWindowFactory",
    51: "BackgroundWindowStone",
    52: "PetrolTanker",
    53: "TreeBushForeground",
    54: "ExperimentalTerrainBoss",
    55: "QuickTrigger",
    56: "TutorialObject",
    57: "VillagerCaptured",
    58: "TrapAlien",
    59: "AmmoCrate",
    60: "CaveParallax1",
    61: "CaveParallax2",
    62: "CaveParallax3",
    63: "Boulder",
    64: "AlienFronds",
    65: "AlienTurrets",
    66: "AlienBackgroundDecoration",
    67: "AlienBoss",
    68: "AlienDoor",
    69: "AlienCage",
    70: "AlienTerrainDecoration",
    71: "Effects",
    72: "QuickTriggerAliens",
    73: "HellBoss",
    74: "HellEnemy",
    75: "CheckPointAirdrop",
    76: "BackgroundWindowVault",
    77: "VentDoodad",
    78: "BackgroundPiecesAlien",
    79: "Fog",
    80: "HellDecoration",
    81: "ParallaxDecoration",
    82: "QuickTriggerHell",
    83: "HellFog",
    84: "HellTurrets",
    85: "BackgroundWindowCity",
    86: "LightFog",
    87: "ForceFieldHell",
    88: "SetpieceBackground",
    89: "SafeArea",
    90: "SandstormDebris",
    91: "CityBackgroundProp",
    92: "RefugeeProps",
    93: "ShopProps",
    94: "ExtraExplosives",
    95: "DesertParallax",
    96: "DesertParallaxFiller",
    97: "BackgroundTrench",
    98: "RoguelikeBonusSpawnPoint",
    99: "Agents",
    100: "ZoomAreas",
    101: "BackgroundTemple",
    102: "DesertFog",
}

TRIGGER_TYPES = {
    0: "Area",
    1: "Time",
    2: "Entity",
    3: "Variable",
    4: "CheckTerrain",
    5: "OnScreen",
    6: "EnemyDeath",
    7: "LevelSuccess",
    8: "LevelFail",
    9: "CheckEnemies",
}

ACTION_TYPES = {
    0: "CameraMove",
    1: "Explosion",
    2: "System",
    3: "Collapse",
    4: "Burn",
    5: "SpawnResource",
    6: "SpawnMooks",
    7: "LevelEvent",
    8: "Bombardment",
    9: "SpawnBlock",
    10: "Variable",
    11: "Weather",
    12: "ExecuteFunction",
    13: "Character",
    14: "AlienSpawn",
    15: "BroChange",
    16: "CallSandworm",
    17: "MammothKopterCommand",
    18: "ChangeAvailableBros",
    19: "ProtectAreaFromReplayedDestruction",
    20: "Sandstorm",
    21: "RogueforceBombardmentChange",
}

LEVEL_EVENT_TYPES = {
    0: "PlayCutscene",
    1: "PlayMusic",
    2: "WinLevel",
    3: "FailLevel",
    4: "EnableTrigger",
    5: "DisableTrigger",
    6: "TriggerTrigger",
    7: "CallHelicopter",
    8: "ShowText",
}


class Reader:
    def __init__(self, data: bytes) -> None:
        self.data = data
        self.pos = 0

    def read_bool(self) -> bool:
        v = self.data[self.pos] != 0
        self.pos += 1
        return v

    def read_u8(self) -> int:
        v = self.data[self.pos]
        self.pos += 1
        return v

    def read_i32(self) -> int:
        v = struct.unpack_from("<i", self.data, self.pos)[0]
        self.pos += 4
        return v

    def read_u32(self) -> int:
        v = struct.unpack_from("<I", self.data, self.pos)[0]
        self.pos += 4
        return v

    def read_f32(self) -> float:
        v = struct.unpack_from("<f", self.data, self.pos)[0]
        self.pos += 4
        return v

    def read_f64(self) -> float:
        v = struct.unpack_from("<d", self.data, self.pos)[0]
        self.pos += 8
        return v

    def read_7bit_int(self) -> int:
        result = 0
        shift = 0
        while True:
            b = self.read_u8()
            result |= (b & 0x7F) << shift
            if (b & 0x80) == 0:
                return result
            shift += 7

    def read_string(self) -> str:
        n = self.read_7bit_int()
        s = self.data[self.pos : self.pos + n].decode("utf-8", errors="replace")
        self.pos += n
        return s

    def read_nullable_string(self) -> str:
        if self.read_bool():
            return self.read_string()
        return ""


def read_action(r: Reader, atype: int) -> dict:
    # TriggerActionInfo.Deserialize (base)
    time_offset = r.read_f32()
    only_hard = r.read_bool()
    name = r.read_nullable_string()
    inner_type = r.read_i32()
    a: dict = {
        "type": ACTION_TYPES.get(atype, f"Action{atype}"),
        "type_id": atype,
        "time_offset": round(time_offset, 4),
        "only_hard": only_hard,
        "name": name,
    }
    if atype == 0:  # CameraMove
        a["col"] = r.read_i32()
        a["row"] = r.read_i32()
        a["zoom"] = round(r.read_f32(), 4)
        a["time"] = round(r.read_f32(), 4)
        a["letterbox"] = r.read_bool()
        a["letterbox_amount"] = round(r.read_f32(), 4)
        a["hold_players"] = r.read_bool()
        a["kill_offscreen"] = r.read_bool()
        a["smooth"] = r.read_bool()
        a["lock_x"] = r.read_bool()
        a["lock_y"] = r.read_bool()
        a["lock_zoom"] = r.read_bool()
        a["unlock_clamp"] = r.read_bool()
        a["hold_letterbox"] = r.read_bool()
        a["rail"] = r.read_bool()
        a["allow_backwards"] = r.read_bool()
        n1 = r.read_i32()
        a["pos_list"] = [[r.read_i32(), r.read_i32()] for _ in range(max(0, n1))]
        n2 = r.read_i32()
        a["times"] = [round(r.read_f32(), 4) for _ in range(max(0, n2))]
        n3 = r.read_i32()
        a["zooms"] = [round(r.read_f32(), 4) for _ in range(max(0, n3))]
    elif atype in (1, 3, 4):  # Explosion / Collapse / Burn
        a["col"] = r.read_i32()
        a["row"] = r.read_i32()
        a["damage"] = r.read_i32()
    elif atype == 2:  # System
        a["player_num"] = r.read_i32()
        a["text"] = r.read_nullable_string()
        a["system_type"] = r.read_i32()
    elif atype == 5:  # SpawnResource
        a["col"] = r.read_i32()
        a["row"] = r.read_i32()
        a["resource"] = r.read_nullable_string()
        a["call_method"] = r.read_nullable_string()
        a["tag"] = r.read_nullable_string()
    elif atype == 6:  # SpawnMooks
        a["col"] = r.read_i32()
        a["row"] = r.read_i32()
        a["mooks"] = r.read_i32()
        a["suicide_mooks"] = r.read_i32()
        a["tumble"] = r.read_bool()
        a["parachute"] = r.read_bool()
        a["is_alert"] = r.read_bool()
        a["is_on_fire"] = r.read_bool()
        a["x_range"] = r.read_i32()
        a["y_range"] = r.read_i32()
        a["spawn_truck"] = r.read_bool()
        a["spawn_undead"] = r.read_bool()
        a["spawn_boomer"] = r.read_bool()
        a["spawn_satan"] = r.read_bool()
    elif atype == 7:  # LevelEvent
        a["pos"] = [r.read_i32(), r.read_i32()] if r.read_bool() else None
        a["pos2"] = [r.read_i32(), r.read_i32()] if r.read_bool() else None
        a["cutscene_num"] = r.read_i32()
        a["value1"] = round(r.read_f32(), 4)
        a["value2"] = round(r.read_f32(), 4)
        a["int1"] = r.read_i32()
        a["fade_in_music"] = r.read_bool()
        a["instant"] = r.read_bool()
        a["target_heli"] = r.read_bool()
        a["display_decimals"] = r.read_bool()
        a["trigger_name"] = r.read_nullable_string()
        a["level_action_type"] = r.read_i32()
        a["cutscene"] = r.read_i32()
    elif atype == 8:  # Bombardment
        a["col"] = r.read_i32()
        a["row"] = r.read_i32()
        a["repeat"] = r.read_bool()
        a["fireball"] = r.read_bool()
        a["fireball_vertical"] = r.read_bool()
        a["damage"] = r.read_i32()
    elif atype == 9:  # SpawnBlock
        a["col"] = r.read_i32()
        a["row"] = r.read_i32()
        a["ground_type"] = r.read_i32()
        a["disturbed"] = r.read_bool()
    elif atype == 10:  # Variable
        a["alter_by"] = round(r.read_f32(), 4)
        a["variable_name"] = r.read_nullable_string()
        a["manipulation"] = r.read_i32()
    elif atype == 11:  # Weather
        a["weather"] = r.read_i32()
        a["rain"] = r.read_i32()
        a["ambience"] = r.read_i32()
    elif atype == 12:  # ExecuteFunction
        a["use_var"] = r.read_bool()
        a["on_bros"] = r.read_bool()
        a["entity"] = r.read_nullable_string()
        a["function"] = r.read_nullable_string()
        a["var_name"] = r.read_nullable_string()
        a["param"] = r.read_nullable_string()
    elif atype == 13:  # Character
        a["commanding_bros"] = r.read_bool()
        a["character_tag"] = r.read_nullable_string()
        n = r.read_i32()
        cmds = []
        for _ in range(max(0, n)):
            tgt = [r.read_i32(), r.read_i32()] if r.read_bool() else None
            cmds.append({
                "target": tgt,
                "variant": r.read_i32(),
                "max_time": round(r.read_f32(), 4),
                "cmd_type": r.read_i32(),
                "ai_cmd": r.read_i32(),
            })
        a["commands"] = cmds
    elif atype == 14:  # AlienSpawn
        a["col"] = r.read_i32()
        a["row"] = r.read_i32()
        a["spawn_rate"] = round(r.read_f32(), 4)
        a["spawn_count"] = r.read_i32()
        a["face_huggers"] = r.read_bool()
        a["melters"] = r.read_bool()
        a["xenomorphs"] = r.read_bool()
        a["mosquitoes"] = r.read_bool()
        a["check_screen"] = r.read_bool()
        a["spawn_offscreen"] = r.read_bool()
        a["direction"] = r.read_i32()
    elif atype == 15:  # BroChange
        a["player_num"] = r.read_i32()
        a["specials"] = r.read_i32()
        a["lives"] = r.read_i32()
        a["hero_type"] = r.read_i32()
    elif atype == 16:  # CallSandworm
        a["pos"] = [r.read_i32(), r.read_i32()] if r.read_bool() else None
        a["direction"] = r.read_i32()
    elif atype == 17:  # MammothKopterCommand
        a["col"] = r.read_i32()
        a["row"] = r.read_i32()
        a["speed"] = round(r.read_f32(), 4)
        a["allow_ahead"] = r.read_bool()
        a["cmd_type"] = r.read_i32()
        n = r.read_i32()
        a["pos_list"] = [[r.read_i32(), r.read_i32()] for _ in range(max(0, n))]
    elif atype == 18:  # ChangeAvailableBros
        n = r.read_i32()
        a["bros"] = [r.read_i32() for _ in range(max(0, n))]
    elif atype == 20:  # Sandstorm
        a["start"] = r.read_bool()
        a["stop"] = r.read_bool()
        a["direction"] = r.read_i32()
        a["delay"] = round(r.read_f64(), 4)
        a["force"] = r.read_i32()
        a["deadly"] = r.read_bool()
    elif atype == 21:  # RogueforceBombardmentChange
        a["start"] = r.read_bool()
        a["stop"] = r.read_bool()
    else:
        raise ValueError(f"Unsupported TriggerActionType {atype} (inner={inner_type})")
    return a


def read_trigger(r: Reader) -> dict:
    bl_c = r.read_i32()
    bl_r = r.read_i32()
    ur_c = r.read_i32()
    ur_r = r.read_i32()
    start_enabled = r.read_bool()
    eval_val = r.read_f32()
    eval_smaller = r.read_bool()
    is_terrain_empty = r.read_bool()
    use_def_brot = r.read_bool()
    use_cust_brot = r.read_bool()
    min_brot = r.read_i32()  # minBrotalityLevel
    assert not (use_cust_brot and min_brot > 0), f"minBrotalityLevel={min_brot} is not ported"
    enemy_death_freq = r.read_i32()
    only_once = r.read_bool()
    name = r.read_nullable_string()
    var_name = r.read_nullable_string()
    tag = r.read_nullable_string()
    ttype = r.read_i32()
    n_actions = r.read_i32()
    actions = []
    for _ in range(n_actions):
        atype = r.read_i32()
        actions.append(read_action(r, atype))
    return {
        "type": TRIGGER_TYPES.get(ttype, f"Trigger{ttype}"),
        "type_id": ttype,
        "bottom_left": [bl_c, bl_r],
        "upper_right": [ur_c, ur_r],
        "start_enabled": start_enabled,
        "eval_value": round(eval_val, 4),
        "eval_smaller": eval_smaller,
        "is_terrain_empty": is_terrain_empty,
        "enemy_death_freq": enemy_death_freq,
        "only_once": only_once,
        "use_default_brotality": use_def_brot,
        "name": name,
        "variable_name": var_name,
        "tag": tag,
        "actions": actions,
    }


def read_doodad(r: Reader) -> dict:
    col = r.read_i32()
    row = r.read_i32()
    variation = r.read_i32()
    only_hard = r.read_bool()
    tag = r.read_nullable_string()
    dtype = r.read_u8()
    trigger = read_trigger(r) if r.read_bool() else None
    return {
        "col": col,
        "row": row,
        "variation": variation,
        "only_hard": only_hard,
        "tag": tag,
        "type_id": dtype,
        "type": DOODAD_NAMES.get(dtype, f"Doodad{dtype}"),
        "trigger": trigger,
    }


def read_map_data(r: Reader) -> dict:
    suppress_announcer = r.read_bool()
    camera_speed = r.read_f32()
    reg_mook_prob = r.read_f32()
    big_mook_prob = r.read_f32()
    suicide_mook_prob = r.read_f32()
    riot_mook_prob = r.read_f32()
    oil_barrel_prob = r.read_f32()
    propane_prob = r.read_f32()
    acid_barrel_prob = r.read_f32()
    spike_trap_prob = r.read_f32()
    mine_field_prob = r.read_f32()
    coconut_prob = r.read_f32()
    spawn_ammo_crates = r.read_bool()
    can_high_five = r.read_bool()
    ammo_freq = r.read_f32()
    ammo_rc = r.read_f32()
    vignetting = r.read_bool()
    bloom = r.read_bool()
    bloom_m = r.read_f32()
    bloom_thresh = r.read_f32()
    force_hard = r.read_bool()
    alien_expl_prob = r.read_f32()
    dm_collapse = r.read_bool()
    collapse_interval = r.read_f32()
    restart_hc = r.read_bool()
    wait_online = r.read_bool()
    fireworks = r.read_bool()
    full_specials = r.read_bool()
    always_bubbles = r.read_bool()
    only_triggers_win = r.read_bool()
    theme_scene = r.read_nullable_string()
    level_desc = r.read_nullable_string()
    hero_spawn_mode = r.read_i32()
    camera_follow_mode = r.read_i32()
    theme = r.read_i32()
    forced_bro = r.read_i32()
    music_type = r.read_i32()
    weather_type = r.read_i32()
    ambience = r.read_i32()
    w = r.read_i32()
    h = r.read_i32()
    fg = [[0] * w for _ in range(h)]
    bg = [[0] * w for _ in range(h)]
    for x in range(w):
        for y in range(h):
            fg[y][x] = r.read_u8()
            bg[y][x] = r.read_u8()
    n_trig = r.read_i32()
    triggers = [read_trigger(r) for _ in range(n_trig)]
    n_dood = r.read_i32()
    doodads = [read_doodad(r) for _ in range(n_dood)]
    n_forced = r.read_i32()
    forced_bros = [r.read_i32() for _ in range(n_forced)]
    return {
        "name": level_desc,
        "theme": theme,
        "theme_scene": theme_scene,
        "hero_spawn_mode": hero_spawn_mode,
        "camera_follow_mode": camera_follow_mode,
        "music_type": music_type,
        "weather_type": weather_type,
        "ambience": ambience,
        "bloom": (round(bloom_m, 4), round(bloom_thresh, 4)) if bloom else None,
        "width": w,
        "height": h,
        "probs": {
            "regular_mook": round(reg_mook_prob, 4),
            "big_mook": round(big_mook_prob, 4),
            "suicide_mook": round(suicide_mook_prob, 4),
            "riot_mook": round(riot_mook_prob, 4),
            "oil_barrel": round(oil_barrel_prob, 4),
            "propane": round(propane_prob, 4),
            "acid_barrel": round(acid_barrel_prob, 4),
        },
        "ammo_crates": spawn_ammo_crates,
        "only_triggers_win": only_triggers_win,
        "fg": fg,
        "bg": bg,
        "triggers": triggers,
        "doodads": doodads,
        "forced_bros": forced_bros,
    }


def load_campaign(raw: bytes) -> dict:
    r = Reader(raw)
    magic = r.read_u32()
    if magic == MAGIC_BINARY_V1:
        return nrbf.load_campaign(raw, DOODAD_NAMES, TRIGGER_TYPES, ACTION_TYPES)
    if magic != MAGIC_BINARY_V2:
        raise ValueError(f"Unexpected campaign magic {magic:#x}")
    name = r.read_nullable_string()
    brodown = r.read_i32()
    n_levels = r.read_i32()
    levels = [read_map_data(r) for _ in range(n_levels)]
    return {
        "name": name,
        "brodown_level": brodown,
        "levels": levels,
        "bytes_read": r.pos,
        "bytes_total": len(raw),
    }


# `QuickTrigger` and `QuickTriggerHell` of the shared prefabs: unseen switches that
# add a trigger to the level in their first frame. The action of every variation and
# how many columns it lies beside its switch.
QUICK_TRIGGERS = {
    (55, 0): (0, "Bombardment 0.0 {col} {row} 0 0 0"),
    (55, 1): (4, "Bombardment 0.0 {col} {row} 0 0 0"),
    (55, 2): (8, "Bombardment 0.0 {col} {row} 0 0 0"),
    (55, 3): (8, "SpawnMooks 0.0 {col} {sky} 3 0 1 64 16 0 0"),
    (55, 4): (8, "SpawnMooks 0.0 {col} {sky} 0 2 1 32 16 0 0"),
    (55, 5): (0, "SpawnMooks 0.0 {col} {sky} 2 0 1 32 16 0 0"),
    (55, 6): (3, "SpawnMooks 0.0 {col} {row} 0 1 0 0 0 1 0"),
    (55, 7): (0, "AmmoCrate 0.0 {col} {drop_row}"),
    (55, 8): (0, "Cage 0.0 {col} {drop_row}"),
    (82, 0): (0, "SpawnMooks 0.0 {col} {row} 0 4 0 0 0 0 0 1"),
    (82, 3): (0, "Bombardment 0.0 {col} {row} 0 1 0"),
    (82, 4): (5, "Bombardment 0.0 {col} {row} 0 1 0"),
    (82, 5): (0, "Bombardment 0.0 {col} {row} 0 2 0"),
    (82, 6): (5, "Bombardment 0.0 {col} {row} 0 2 0"),
    (82, 7): (-3, "Bombardment 0.0 {col} {row} 0 2 0"),
    (82, 8): (10, "Bombardment 0.0 {col} {row} 0 2 0"),
    (82, 10): (9, "SpawnMooks 0.04 {col} {row} 0 0 0 0 0 0 0 1 0 1"),
    (82, 12): (-6, "SpawnMooks 1.0 {col} {row} 0 0 0 0 0 0 0 1 0 1"),
    (82, 13): (2, "SpawnMooks 2.0 {col} {row} 0 0 0 0 0 0 0 1 0 1"),
    (82, 15): (5, "SpawnMooks 0.04 {col} {row} 0 0 0 0 0 0 0 1 0 1"),
    (82, 16): (13, "Bombardment 0.0 {col} {row} 0 2 0"),
    (82, 17): (16, "Bombardment 0.0 {col} {row} 0 2 0"),
}
# `UndeadMooksDoodad`: `(collumnSize // 2, rowSize // 2)` overrides `(2, 3)` of `BombardmentDoodad`.
QUICK_TRIGGER_HALF_EXTENTS = {
    (82, 0): (1, 5),
    (82, 10): (1, 7),
    (82, 12): (1, 7),
    (82, 13): (1, 7),
    (82, 15): (1, 7),
}
# `ParadropDooadad.Setup` runs before the camera, while `SortOfFollow.maxY` is 1000.
PARADROP_ROW = 65


def quick_trigger(d: dict) -> list[str]:
    """`BombardmentDoodad.Setup`, `ParadropDooadad.Setup`, `UndeadMooksDoodad.Setup`, and `AirdropTriggerDoodad.Setup`."""
    kind = (d["type_id"], d["variation"])
    offset, action = QUICK_TRIGGERS[kind]
    half_c, half_r = QUICK_TRIGGER_HALF_EXTENTS.get(kind, (2, 3))
    col, row = d["col"], d["row"]
    if kind in ((55, 7), (55, 8)):
        right = col + 1 + (1 if kind == (55, 8) else 0)
        return [
            f"TRIGGER Area {col - 1} {row - 4} {right} {row + 12} 0 0",
            "ACTION " + action.format(col=col + offset, drop_row=row + 26),
        ]
    when = "OnScreen" if kind == (55, 6) else "Area"
    half_c, half_r = (1, 5) if kind == (82, 0) else (2, 3)
    return [
        f"TRIGGER {when} {col - half_c} {row - half_r} {col + half_c} {row + half_r} 0 0",
        "ACTION " + action.format(col=col + offset, row=row, sky=PARADROP_ROW),
    ]


def format_spawn_mooks(a: dict) -> str:
    """Serialize `SpawnMooksActionInfo` preserving compact format for existing levels."""
    delay = a.get("time_offset", 0.0)
    para = 1 if a.get("parachute") else 0
    undead = int(bool(a.get("spawn_undead")))
    boomer = int(bool(a.get("spawn_boomer")))
    satan = int(bool(a.get("spawn_satan")))
    if boomer or satan:
        tail = f" {undead} {boomer} {satan}"
    elif undead:
        tail = " 1"
    else:
        tail = ""
    return (
        f"ACTION SpawnMooks {delay} {a['col']} {a['row']} "
        f"{a.get('mooks', 0)} {a.get('suicide_mooks', 0)} {para} "
        f"{a.get('x_range', 0)} {a.get('y_range', 0)} "
        f"{int(a['is_alert'])} {int(a['spawn_truck'])}{tail}"
    )


# Doodads whose units take the orders of a `CharacterAction`: Satan, the mooks,
# the aliens, the vehicles, the minibosses (Dolf), the villagers, and the Hell enemies.
ACTORS = (4, 5, 6, 7, 9, 42, 74)
CALLS = {
    "GoUp": (48,),
    "GoDown": (48,),
    "DestroyUnit": (4,),
    "DestroyCharacter": (4, 5, 6),
    "QuietDeath": (5, 42),
    "Death": (5,),
    "Gib": (5,),
    "Activate": (25, 44, 47, 74),
    "Deactivate": (74,),
    "Launch": (21, 63),
}
SPAWN_RESOURCES = {
    "Aliens/ZAlienFaceHugger": "AlienFaceHugger",
    "Aliens/ZAlienXenomorph": "AlienXenomorph",
    "Aliens/ZAlienBrute": "AlienBrute",
    "Aliens/ZAlienMelter": "AlienMelter",
}


def doodads_tagged(lvl: dict, tag: str, kinds: tuple[int, ...]) -> list[dict]:
    """`Map.GetDoodadsByTag` (case-insensitive)."""
    want = tag.upper()
    return [
        d
        for d in lvl["doodads"]
        if d["tag"] and d["tag"].upper() == want and d["type_id"] in kinds and not d["only_hard"]
    ]


def order(command: dict) -> str | None:
    """`CharacterCommandType` / `EnemyActionType`; None if it is not ported."""
    (col, row), seconds = command["target"], command["max_time"]
    if command["cmd_type"] == 0:  # CharacterCommandType.Move (PathAgent)
        return f"path:{col},{row}"
    if command["cmd_type"] != 2:  # AICommand
        return None
    return {
        0: f"wait:{seconds}",
        1: f"fire:{seconds}",
        2: f"move:{col},{row}",
        3: "look",
        4: "greet",
        5: "question",
        6: f"face:{col},{seconds}",
        7: "idle",
        8: f"special:{seconds}",
        12: "sound",
        13: f"path:{col},{row}",
        14: "alert",
        15: f"panic:{seconds}",
        20: "laugh",
    }.get(command["ai_cmd"])


def write_level_full(lvl: dict, out_path: Path) -> None:
    """Write a lossless `.full` level file using the exact same `RAWFG`/`RAWBG`/
    `DOODAD` schema as `level1a.full`, extended with `META`, `TRIGGER`, and
    `ACTION` lines (zero external parser dependencies in Rust)."""
    w, h = lvl["width"], lvl["height"]
    # Exact `Map.FindStartLocation` scan at x = 80 (col 5): scan top-down
    # until an empty cell is followed by a solid block, landing on row + 1.
    spawn_col, spawn_row = 5, 11
    for d in lvl["doodads"]:
        if d["type"] == "SpawnPoint":
            spawn_col, spawn_row = d["col"], d["row"]
            break
    else:
        col = min(5, w - 1)
        saw_air = False
        for i in range(1, h):
            row = h - i - 1
            if lvl["fg"][row][col] != 0:
                if saw_air:
                    spawn_col, spawn_row = col, row + 1
                    break
            else:
                saw_air = True

    def ascii_fg(v: int) -> str:
        return {
            0: ".", 1: "#", 2: "B", 4: "=", 6: "H", 8: "X",
            12: "F", 13: "S", 16: "o", 17: "P", 18: "W", 19: "T",
            20: "^", 21: "R", 43: "e",
        }.get(v, "?")

    def ascii_bg(v: int) -> str:
        return {0: ".", 7: "e", 9: "b"}.get(v, "?")

    lines = [f"{w} {h}", f"SPAWN {spawn_col} {spawn_row}"]
    for y in range(h - 1, -1, -1):
        lines.append("".join(ascii_fg(v) for v in lvl["fg"][y]))
    for y in range(h - 1, -1, -1):
        lines.append("".join(ascii_bg(v) for v in lvl["bg"][y]))
    lines.append("RAWFG")
    for y in range(h - 1, -1, -1):
        lines.append("".join(f"{v:02x}" for v in lvl["fg"][y]))
    lines.append("RAWBG")
    for y in range(h - 1, -1, -1):
        lines.append("".join(f"{v:02x}" for v in lvl["bg"][y]))

    bloom = " bloom={},{}".format(*lvl["bloom"]) if lvl["bloom"] else ""
    music = f" music={lvl['music_type']}" if lvl["music_type"] else ""
    only_win = " only_triggers_win=1" if lvl.get("only_triggers_win") else ""
    forced = (
        f" forced_bros={','.join(str(b) for b in lvl['forced_bros'])}"
        if lvl.get("forced_bros")
        else ""
    )
    lines.append(
        f"META theme={lvl['theme']} spawn_mode={lvl['hero_spawn_mode']} "
        f"suicide_mook={lvl['probs']['suicide_mook']} big_mook={lvl['probs']['big_mook']} "
        f"oil={lvl['probs']['oil_barrel']} propane={lvl['probs']['propane']} "
        f"acid={lvl['probs']['acid_barrel']} "
        f"ammo_crates={int(lvl['ammo_crates'])} "
        f"weather={lvl['weather_type']} ambience={lvl['ambience']}{music}{bloom}{only_win}{forced}"
    )

    for d in lvl["doodads"]:
        if d["only_hard"]:
            continue
        lines.append(f"DOODAD {d['col']} {d['row']} {d['type_id']} {d['variation']}")

    kinds = ("Area", "OnScreen", "Time", "Entity", "CheckTerrain", "Variable", "EnemyDeath")
    activated_names = {
        a["trigger_name"].upper()
        for tr in lvl["triggers"]
        for a in tr["actions"]
        if not a.get("only_hard")
        and a["type"] == "LevelEvent"
        and a.get("level_action_type") == 4
        and a.get("trigger_name")
    }
    triggers = [
        tr
        for tr in lvl["triggers"]
        if tr["type"] in kinds
        and (tr["start_enabled"] or tr["name"].upper() in activated_names)
    ]
    for tr in triggers:
        bl_c, bl_r = tr["bottom_left"]
        ur_c, ur_r = tr["upper_right"]
        if tr["type"] == "Entity":
            tagged = [d for d in lvl["doodads"] if d["tag"] == tr["tag"] and not d["only_hard"]]
            assert tagged, f"units with the tag {tr['tag']!r}: {tagged}"
            bl_c, bl_r = ur_c, ur_r = tagged[0]["col"], tagged[0]["row"]
        once = 1 if tr["only_once"] else 0
        brotality = 1 if tr["use_default_brotality"] else 0
        extra = ""
        if tr["type"] == "CheckTerrain":
            extra = f" {1 if tr['is_terrain_empty'] else 0}"
        elif tr["type"] == "Entity" and len(tagged) > 1:
            extra = "".join(f" {d['col']} {d['row']}" for d in tagged[1:])
        elif tr["type"] == "Variable":
            extra = f" {tr['eval_value']} {1 if tr['eval_smaller'] else 0} {tr['variable_name']}"
        elif tr["type"] == "EnemyDeath":
            extra = f" {tr['enemy_death_freq']}"
        if not tr["start_enabled"]:
            extra += " disabled"
        lines.append(
            f"TRIGGER {tr['type']} {bl_c} {bl_r} {ur_c} {ur_r} {once} {brotality}{extra}"
        )
        for a in tr["actions"]:
            if a.get("only_hard"):
                continue
            t = a["type"]
            delay = a.get("time_offset", 0.0)
            # `Burn` lights a block whose component is disabled until something
            # damages it, so the fire never begins in the original.
            if t in ("Collapse", "Explosion"):
                lines.append(f"ACTION {t} {delay} {a['col']} {a['row']} {a.get('damage', 0)}")
            elif t == "SpawnMooks":
                lines.append(format_spawn_mooks(a))
            elif t == "Bombardment":
                rep = 1 if a.get("repeat") else 0
                # `CreateScriptedBombardment`: 1 falls aslant, 2 from above.
                fb = 1 if a["fireball"] else 2 * int(a["fireball_vertical"])
                lines.append(
                    f"ACTION Bombardment {delay} {a['col']} {a['row']} {rep} {fb} {a.get('damage', 0)}"
                )
            elif t == "CameraMove":
                assert not a["rail"], "rail cameras follow the heroes and are not ported"
                legs = "".join(f" {c} {r} {t}" for (c, r), t in zip(a["pos_list"], a["times"]))
                # `CameraMoveAction.CurrentZoom`: a missing value repeats the last one.
                zooms = a["zooms"] or [a["zoom"]]
                zooms = [zooms[min(i, len(zooms) - 1)] for i in range(len(a["pos_list"]))]
                zooms = "".join(f" {z}" for z in zooms)
                bars = a["letterbox_amount"] if a["letterbox"] else "-"
                lines.append(
                    f"ACTION CameraMove {delay} {a['col']} {a['row']} {a['zoom']} {a['time']} "
                    f"{int(a['hold_players'])} {bars}{legs} zooms {int(a['lock_zoom'])}{zooms}"
                    f"{' lock_x' if a['lock_x'] else ''}"
                    f"{' lock_y' if a['lock_y'] else ''}"
                )
            elif t == "SpawnBlock" and a["ground_type"] == 81:  # StandardCage
                assert a["disturbed"], "a cage without a parachute is not ported"
                lines.append(f"ACTION Cage {delay} {a['col']} {a['row']}")
            elif t == "SpawnBlock" and a["ground_type"] == 73:  # AmmoCrate
                assert a["disturbed"], "an ammo crate without a parachute is not ported"
                lines.append(f"ACTION AmmoCrate {delay} {a['col']} {a['row']}")
            elif t == "SpawnResource" and a.get("resource") in SPAWN_RESOURCES:
                kind = SPAWN_RESOURCES[a["resource"]]
                lines.append(f"ACTION SpawnAlien {delay} {a['col']} {a['row']} {kind}")
            elif t == "SpawnResource" and a.get("resource") == "Boss/Boss_Tank":
                lines.append(f"ACTION SpawnBossTank {delay} {a['col']} {a['row']}")
            elif t == "Character" and a["commanding_bros"]:
                for command in a["commands"]:
                    if command["cmd_type"] == 0:  # Move
                        col, row = command["target"]
                        lines.append(f"ACTION Walk {delay} {col} {row} {command['max_time']}")
            elif t == "Character":
                actor_cells = [(d["col"], d["row"]) for d in doodads_tagged(lvl, a["character_tag"], ACTORS)]
                for other_tr in triggers:
                    for sa in other_tr["actions"]:
                        if (
                            sa.get("type") == "SpawnResource"
                            and sa.get("tag") == a["character_tag"]
                            and sa.get("resource") in SPAWN_RESOURCES
                        ):
                            cell = (sa["col"], sa["row"])
                            if cell not in actor_cells:
                                actor_cells.append(cell)
                orders = [order(command) for command in a["commands"]]
                if None in orders:
                    print(f"  not ported: orders for {a['character_tag']!r} of {lvl['name']!r}")
                    continue
                if not actor_cells:
                    # `CharacterAction.Start`: if no doodad in the level carries the tag at
                    # all (orphaned editor tag like `FlameMook` in `Gates - with souls`),
                    # `Map.GetDoodadsByTag` returns empty and the action finishes immediately.
                    want = a["character_tag"].upper()
                    has_any = any(
                        d["tag"] and d["tag"].upper() == want and not d["only_hard"]
                        for d in lvl["doodads"]
                    )
                    if has_any:
                        print(f"  not ported: orders for {a['character_tag']!r} of {lvl['name']!r}")
                    continue
                for col, row in actor_cells:
                    lines.append(f"ACTION Orders {delay} {col} {row} {' '.join(orders)}")
            elif t == "ExecuteFunction":
                if a.get("on_bros") and a.get("function") in ("SetImmuneToOutOfBounds", "Stun"):
                    lines.append(f"ACTION CallBros {delay} {a['function']}")
                    continue
                callees = doodads_tagged(lvl, a["entity"], CALLS.get(a["function"], ()))
                if not callees:
                    want = a["entity"].upper()
                    has_any = any(
                        d["tag"] and d["tag"].upper() == want and not d["only_hard"]
                        for d in lvl["doodads"]
                    )
                    if a["function"] not in CALLS or has_any:
                        print(f"  not ported: {a['function']} of {a['entity']!r} of {lvl['name']!r}")
                for d in callees:
                    lines.append(f"ACTION Call {delay} {d['col']} {d['row']} {a['function']}")
            elif t == "BroChange":
                if a["specials"] >= 0:
                    lines.append(f"ACTION Specials {delay} {a['specials']}")
                if a["lives"] > 0:
                    lines.append(f"ACTION Lives {delay} {a['lives']}")
            elif t == "Weather":
                lines.append(f"ACTION Weather {delay} {a['weather']} {a['rain']} {a['ambience']}")
            elif t == "AlienSpawn":
                kind = (
                    0
                    if a["face_huggers"]
                    else 3
                    if a["melters"]
                    else 1
                    if a["xenomorphs"]
                    else 4
                )
                lines.append(
                    f"ACTION AlienSpawn {delay} {a['col']} {a['row']} {a['direction']} "
                    f"{kind} {a['spawn_count']} {a['spawn_rate']} "
                    f"{int(a['check_screen'])} {int(a['spawn_offscreen'])}"
                )
            elif t == "CallSandworm":
                col, row = a["pos"] or (0, 0)
                lines.append(f"ACTION CallSandworm {delay} {col} {row} {a['direction']}")
            elif t == "Variable":
                lines.append(
                    f"ACTION Variable {delay} {a['manipulation']} {a['alter_by']} {a['variable_name']}"
                )
            elif t == "LevelEvent" and a.get("level_action_type") == 8:  # CallHelicopter
                col, row = a["pos"] or (0, 0)
                lines.append(f"ACTION CallHelicopter {delay} {col} {row}")
            elif t == "LevelEvent" and a.get("level_action_type") == 9:  # TimeSlowdown
                lines.append(f"ACTION TimeSlowdown {delay} {a['value1']} {a['value2']}")
            elif t == "LevelEvent" and a.get("level_action_type") == 15:  # StopTriggerAction
                lines.append(f"ACTION StopTriggerAction {delay} {a.get('trigger_name', '')}")
            elif t == "LevelEvent" and a.get("level_action_type") == 16:  # TextDisplayContinuous
                act_name = a.get("name") or "_"
                dec = int(a.get("display_decimals", False))
                lines.append(
                    f"ACTION TextDisplayContinuous {delay} {act_name} {dec} {a.get('trigger_name', '')}"
                )
            elif t == "LevelEvent" and a.get("level_action_type") == 18:  # ChangeImageEffectsIntensity
                lines.append(f"ACTION Bloom {delay} {a['value1']} {a['value2']}")
            elif t == "LevelEvent" and a.get("level_action_type") == 19:  # CallHellPortal
                col, row = a["pos"] or (0, 0)
                lines.append(f"ACTION CallHellPortal {delay} {col} {row}")
            elif t == "LevelEvent" and a.get("level_action_type") == 20:  # CallFakeHelicopter
                col, row = a["pos"] or (0, 0)
                lines.append(f"ACTION CallFakeHelicopter {delay} {col} {row}")
            elif t == "LevelEvent" and a.get("level_action_type") == 21:  # CallLaserBeam
                c1, r1 = a["pos"] or (0, 0)
                c2, r2 = a["pos2"] or (0, 0)
                lines.append(
                    f"ACTION CallLaserBeam {delay} {c1} {r1} {c2} {r2} {int(a['target_heli'])}"
                )
            elif t == "LevelEvent" and a.get("level_action_type") == 22:  # SetCameraZoom
                lines.append(f"ACTION CameraZoom {delay} {a['value1']} {a['value2']}")
            elif t == "LevelEvent" and a.get("level_action_type") == 23:  # DamageUnit
                targets = doodads_tagged(lvl, a.get("trigger_name", ""), ACTORS)
                if targets:
                    for d in targets:
                        lines.append(f"ACTION DamageUnit {delay} {d['col']} {d['row']} {a['int1']}")
                else:
                    lines.append(f"ACTION LevelEvent {delay} 23 {a['int1']}")
            elif t == "LevelEvent" and a.get("level_action_type") == 25:  # TeleportBros
                col, row = a["pos"] or (0, 0)
                lines.append(f"ACTION TeleportBros {delay} {col} {row}")
            elif t == "LevelEvent" and a.get("level_action_type") == 35:  # CameraShake
                lines.append(f"ACTION CameraShake {delay} {a['value1']} {a['value2']}")
            elif t == "LevelEvent":
                arg = a.get("cutscene", 0)
                if a.get("level_action_type") == 2 and arg == 0:
                    # Legacy unmigrated Cutscene trigger (`cutscene == 0` / default enum).
                    continue
                # SwitchToBossMusic, SwitchToOminousMusic, DamageUnit
                if a.get("level_action_type") in (3, 17, 23):
                    arg = a["int1"]
                if a.get("level_action_type") in (4, 5):  # ActivateTrigger / DeactivateTrigger
                    want = a["trigger_name"].upper()
                    arg = next(i for i, x in enumerate(triggers) if x["name"].upper() == want)
                if a.get("level_action_type") == 7:  # LevelEndSuccessSilent
                    arg = int(a.get("instant", False))
                if a.get("level_action_type") in (26, 27):  # FadeFromBlack / FadeToBlack
                    arg = round(a.get("value1", 0.0) * 1000.0)
                lines.append(f"ACTION LevelEvent {delay} {a.get('level_action_type', 0)} {arg}")
    # After the others: `DeactivateTrigger` counts them.
    for d in lvl["doodads"]:
        if d["type_id"] in (55, 82) and not d["only_hard"]:
            lines += quick_trigger(d)
        elif d["type_id"] == 72 and d["variation"] in (3, 4) and not d["only_hard"]:
            # `CallSandwormDoodad.Setup` (`CallSandwormTriggerObjectRight/Left`: 2x26, dir=5/4).
            col, row = d["col"], d["row"]
            direction = 5 if d["variation"] == 3 else 4
            lines.append(f"TRIGGER Area {col - 1} {row - 13} {col + 1} {row + 13} 0 0")
            lines.append(f"ACTION CallSandworm 0.0 {col} {row} {direction}")
    # Doodad-attached entity triggers (e.g. `AltarBase` on `DoodadType.Switch`).
    for d in lvl["doodads"]:
        tr = d.get("trigger")
        if tr is None or d["only_hard"] or d["type_id"] != 24 or not tr["actions"]:
            continue
        once = 1 if tr["only_once"] else 0
        brotality = 1 if tr["use_default_brotality"] else 0
        lines.append(
            f"TRIGGER Altar {d['col']} {d['row']} {d['col']} {d['row']} {once} {brotality}"
        )
        for a in tr["actions"]:
            if a.get("only_hard"):
                continue
            t = a["type"]
            delay = a.get("time_offset", 0.0)
            if t == "SpawnMooks":
                lines.append(format_spawn_mooks(a))
            elif t in ("Collapse", "Explosion"):
                lines.append(f"ACTION {t} {delay} {a['col']} {a['row']} {a.get('damage', 0)}")
            else:
                print(f"  not ported: altar action {t!r} of {lvl['name']!r}")

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text("\n".join(lines) + "\n")


_STREAMING_ENV = None


def load_text_asset_bytes(name: str) -> bytes:
    global _STREAMING_ENV
    if _STREAMING_ENV is None:
        _STREAMING_ENV = UnityPy.load(str(STREAMING))
    for obj in _STREAMING_ENV.objects:
        if obj.type.name == "TextAsset":
            d = obj.read()
            if getattr(d, "m_Name", None) == name:
                return d.m_Script.encode("utf-8", "surrogateescape")
    raise FileNotFoundError(f"TextAsset {name!r} not found in {STREAMING}")


def main() -> None:
    campaigns = [
        ("WM_Intro(mouse)", {0: "level1a", 1: "level1", 2: "level2b", 3: "level2"}),
        (
            "WM_Mission1(mouse)",
            {0: "level3b", 1: "level_suicide", 2: "level_trucks", 3: "level_kopterboss"},
        ),
        (
            "WM_Mission2 (mouse)",
            {0: "level_dogs", 1: "level_propane", 2: "level_scout", 3: "level_mooklauncher"},
        ),
        (
            "WM_City1(mouse)",
            {
                0: "level_city1",
                1: "level_grenadier",
                2: "level_city_demo",
                3: "level_city_ziplines",
            },
        ),
        (
            "WM_City2(mouse)",
            {
                0: "level_korea_ziplines",
                1: "level_big_suicide",
                2: "level_grenadier_pit",
                3: "level_quiet_city",
                4: "level_skyfortress",
            },
        ),
        (
            "WM_Bombardment(mouse)",
            {0: "level_burning1", 1: "level_drills_bombardment", 2: "level_mammoth"},
        ),
        (
            "WM_Bombardment2(mouse)",
            {
                0: "level_ng_bombardment",
                1: "level_ng_scout",
                2: "level_ng_tanks",
                3: "level_ng_boss",
            },
        ),
        (
            "WM_Hell",
            {
                0: "level_hell_portal_intro",
                1: "level_hell_intro_zip",
                2: "level_hell1",
                3: "level_hell_tomb",
                4: "level_hell_temple",
                5: "level_hell_trench",
                6: "level_hell_satan_taunt",
                7: "level_hell_portal",
                8: "level_hell_deep_throat",
                9: "level_hell_gates",
                10: "level_hell_worm_trap",
                11: "level_beefysatan",
                12: "level_hell_satan_run",
                13: "level_megasatan",
            },
        ),
        (
            "WM_AlienMission1(mouse)",
            {
                0: "level_panama_start",
                1: "level_panama_prelude",
                2: "level_panama_aliens",
                3: "level_panama_facehuggers",
                4: "level_panama_cliff",
                5: "level_sandworm",
            },
        ),
        (
            "WM_AlienMission2(mouse)",
            {
                0: "level_congo_elevator",
                1: "level_congo_deeper",
                2: "level_congo_backtoback",
                3: "level_congo_brute",
                4: "level_alienqueen",
            },
        ),
        (
            "WM_AlienMission3(mouse)",
            {
                0: "level_hi_sawblades",
                1: "level_hi_melters",
                2: "level_hi_broodworms",
                3: "level_hi_worm_diving",
                4: "level_hi_worm_boss",
            },
        ),
        (
            "WM_AlienMission4(mouse)",
            {
                0: "level_amazon_alien0",
                1: "level_alien1",
                2: "level_amazon_mosquitoes",
                3: "level_amazon_survival",
                4: "level_amazon_boss",
            },
        ),
        (
            "WM_KazakhstanRainy(mouse)",
            {
                0: "level_short_bunker",
                1: "level_bunker_islands",
                2: "level_turrets",
                3: "level_goliath",
            },
        ),
        (
            "WM_KazakhstanIndustrial(mouse)",
            {
                0: "level_kz_sawmill",
                1: "level_kz_base1",
                2: "level_kz_industrial",
                3: "level_kz_boss",
            },
        ),
        (
            "WM_Village1(mouse)",
            {
                0: "level_ph_village",
                1: "level_ph_mookdoor",
                2: "level_ph_knife_suicide",
                3: "level_ph_dolph_boss",
            },
        ),
        (
            "WM_Whitehouse",
            {
                0: "level_whitehouse",
            },
        ),
        (
            "Challenge_Ammo",
            {
                0: "level_covert_ammo",
            },
        ),
        (
            "Challenge_Dash",
            {
                0: "level_covert_dash",
            },
        ),
        (
            "Challenge_MacBrover",
            {
                0: "level_covert_macbrover",
            },
        ),
        (
            "Challenge_Mech1",
            {
                0: "level_covert_mech",
            },
        ),
        (
            "Challenge_TimeBro",
            {
                0: "level_covert_timebro",
            },
        ),
        (
            "Challenge_Alien",
            {
                0: "level_covert_alien",
            },
        ),
        (
            "MuscleTemple_1",
            {
                0: "level_temple1",
            },
        ),
        (
            "MuscleTemple_2",
            {
                0: "level_temple2_oasis",
                1: "level_temple2_flex",
            },
        ),
        (
            "MuscleTemple_3",
            {
                0: "level_temple3_approach",
                1: "level_temple3_caves",
            },
        ),
        (
            "MuscleTemple_4",
            {
                0: "level_temple4_dig",
                1: "level_temple4_caves",
            },
        ),
        (
            "DefaultDeathmatch",
            {
                0: "dm_00",
                1: "dm_01",
                2: "dm_02",
                3: "dm_03",
                4: "dm_04",
                5: "dm_05",
                6: "dm_06",
                7: "dm_07",
                8: "dm_08",
                9: "dm_09",
                10: "dm_10",
                11: "dm_11",
                12: "dm_12",
                13: "dm_13",
                14: "dm_14",
            },
        ),
        (
            "DefaultBrodown",
            {
                0: "brodown_0",
            },
        ),
        (
            "DefaultRace",
            {
                0: "race_00",
                1: "race_01",
                2: "race_02",
                3: "race_03",
                4: "race_04",
            },
        ),
        (
            "BossRushCampaign",
            {
                0: "boss_00",
                1: "boss_01",
                2: "boss_02",
                3: "boss_03",
                4: "boss_04",
                5: "boss_05",
                6: "boss_06",
                7: "boss_07",
                8: "boss_08",
                9: "boss_09",
                10: "boss_10",
            },
        ),
        (
            "VIETNAM",
            {i: f"arcade/arcade_{i:02d}" for i in range(64)},
        ),
    ]
    for camp_name, slug_map in campaigns:
        raw = load_text_asset_bytes(camp_name)
        camp = load_campaign(raw)
        print(
            f"Parsed {camp['name']!r}: {len(camp['levels'])} levels "
            f"({camp['bytes_read']}/{camp['bytes_total']} bytes)"
        )
        for idx, slug in slug_map.items():
            lvl = camp["levels"][idx]
            # Keep `level1a.full` intact (verified by `verify_level1a.py`), and write
            # all other missions to `assets/local/levels/<slug>.full`!
            out_path = OUT / "levels" / f"{slug}.full"
            if slug != "level1a":
                out_path.parent.mkdir(parents=True, exist_ok=True)
                write_level_full(lvl, out_path)
            d_counts: dict[str, int] = {}
            for d in lvl["doodads"]:
                if not d["only_hard"]:
                    d_counts[d["type"]] = d_counts.get(d["type"], 0) + 1
            ent_trigs = sum(1 for d in lvl["doodads"] if d["trigger"] is not None)
            print(
                f"  [{idx}] {lvl['name']:22s} -> {slug:16s} {lvl['width']}x{lvl['height']} "
                f"theme={lvl['theme']} spawn_mode={lvl['hero_spawn_mode']} "
                f"probs={lvl['probs']} triggers={len(lvl['triggers'])}+{ent_trigs}ent"
            )
            print(f"       doodads: {dict(sorted(d_counts.items()))}")


if __name__ == "__main__":
    main()
