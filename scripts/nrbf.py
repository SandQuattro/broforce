#!/usr/bin/env python3
"""
Pure-Python .NET BinaryFormatter (MS-NRBF) deserializer for Broforce v1 binary
campaign files (`FileIO.BinCampaignVersion = 2424242410`).

Converts the deserialized `Campaign` object graph into the exact dictionary
schema returned by `scripts/extract_campaigns.py:load_campaign()`.
"""

from __future__ import annotations

import math
import struct
from typing import Any

MAGIC_BINARY_V1 = 2424242410

# MS-NRBF RecordTypeEnum (section 2.1.2.1)
REC_SERIALIZED_STREAM_HEADER = 0
REC_CLASS_WITH_ID = 1
REC_SYSTEM_CLASS_WITH_MEMBERS = 2
REC_CLASS_WITH_MEMBERS = 3
REC_SYSTEM_CLASS_WITH_MEMBERS_AND_TYPES = 4
REC_CLASS_WITH_MEMBERS_AND_TYPES = 5
REC_BINARY_OBJECT_STRING = 6
REC_BINARY_ARRAY = 7
REC_MEMBER_PRIMITIVE_TYPED = 8
REC_MEMBER_REFERENCE = 9
REC_OBJECT_NULL = 10
REC_MESSAGE_END = 11
REC_BINARY_LIBRARY = 12
REC_OBJECT_NULL_MULTIPLE_256 = 13
REC_OBJECT_NULL_MULTIPLE = 14
REC_ARRAY_SINGLE_PRIMITIVE = 15
REC_ARRAY_SINGLE_OBJECT = 16
REC_ARRAY_SINGLE_STRING = 17

# MS-NRBF BinaryTypeEnum (section 2.1.2.2)
BT_PRIMITIVE = 0
BT_STRING = 1
BT_OBJECT = 2
BT_SYSTEM_CLASS = 3
BT_CLASS = 4
BT_OBJECT_ARRAY = 5
BT_STRING_ARRAY = 6
BT_PRIMITIVE_ARRAY = 7

# MS-NRBF PrimitiveTypeEnum (section 2.1.2.3)
PT_BOOLEAN = 1
PT_BYTE = 2
PT_CHAR = 3
PT_DECIMAL = 5
PT_DOUBLE = 6
PT_INT16 = 7
PT_INT32 = 8
PT_INT64 = 9
PT_SBYTE = 10
PT_SINGLE = 11
PT_TIMESPAN = 12
PT_DATETIME = 13
PT_UINT16 = 14
PT_UINT32 = 15
PT_UINT64 = 16
PT_NULL = 17
PT_STRING = 18

_PRIMITIVE_STRUCTS: dict[int, tuple[str, int]] = {
    PT_BOOLEAN: ("<?", 1),
    PT_BYTE: ("<B", 1),
    PT_DOUBLE: ("<d", 8),
    PT_INT16: ("<h", 2),
    PT_INT32: ("<i", 4),
    PT_INT64: ("<q", 8),
    PT_SBYTE: ("<b", 1),
    PT_SINGLE: ("<f", 4),
    PT_TIMESPAN: ("<q", 8),
    PT_DATETIME: ("<q", 8),
    PT_UINT16: ("<H", 2),
    PT_UINT32: ("<I", 4),
    PT_UINT64: ("<Q", 8),
}


class NrbfRef:
    """Deferred MemberReference placeholder resolved after MessageEnd."""

    __slots__ = ("id_ref",)

    def __init__(self, id_ref: int) -> None:
        self.id_ref = id_ref


class NrbfObject:
    """Deserialized .NET class/struct instance."""

    __slots__ = ("class_name", "fields")

    def __init__(self, class_name: str, fields: dict[str, Any]) -> None:
        self.class_name = class_name
        self.fields = fields

    def get(self, name: str, default: Any = None) -> Any:
        if name in self.fields:
            return self.fields[name]
        backing = f"<{name}>k__BackingField"
        if backing in self.fields:
            return self.fields[backing]
        suffix = f"+{name}"
        for k, v in self.fields.items():
            if k.endswith(suffix):
                return v
        return default

    def __repr__(self) -> str:
        return f"NrbfObject({self.class_name!r}, keys={list(self.fields.keys())!r})"


class NrbfArray:
    """Deserialized .NET array (1D or multi-dimensional rectangular)."""

    __slots__ = ("lengths", "items")

    def __init__(self, lengths: list[int], items: list[Any]) -> None:
        self.lengths = lengths
        self.items = items


class _ClassDef:
    __slots__ = ("name", "member_names", "member_types")

    def __init__(
        self,
        name: str,
        member_names: list[str],
        member_types: list[tuple[int, Any]] | None,
    ) -> None:
        self.name = name
        self.member_names = member_names
        self.member_types = member_types


class NrbfReader:
    """Complete pure-Python MS-NRBF stream reader (records 0..17)."""

    def __init__(self, data: bytes, offset: int = 0) -> None:
        self.data = data
        self.pos = offset
        self.libraries: dict[int, str] = {}
        self.class_defs: dict[int, _ClassDef] = {}
        self.objects: dict[int, Any] = {}
        self.root_id: int = 0

    def _read_u8(self) -> int:
        v = self.data[self.pos]
        self.pos += 1
        return v

    def _read_i32(self) -> int:
        v = struct.unpack_from("<i", self.data, self.pos)[0]
        self.pos += 4
        return v

    def _read_7bit_int(self) -> int:
        result = 0
        shift = 0
        while True:
            b = self._read_u8()
            result |= (b & 0x7F) << shift
            if (b & 0x80) == 0:
                return result
            shift += 7

    def _read_string(self) -> str:
        n = self._read_7bit_int()
        s = self.data[self.pos : self.pos + n].decode("utf-8", errors="replace")
        self.pos += n
        return s

    def _read_char(self) -> str:
        b0 = self.data[self.pos]
        if b0 < 0x80:
            n = 1
        elif (b0 & 0xE0) == 0xC0:
            n = 2
        elif (b0 & 0xF0) == 0xE0:
            n = 3
        else:
            n = 4
        s = self.data[self.pos : self.pos + n].decode("utf-8", errors="replace")
        self.pos += n
        return s

    def _read_primitive(self, ptype: int) -> Any:
        info = _PRIMITIVE_STRUCTS.get(ptype)
        if info is not None:
            fmt, size = info
            val = struct.unpack_from(fmt, self.data, self.pos)[0]
            self.pos += size
            return val
        if ptype == PT_CHAR:
            return self._read_char()
        if ptype in (PT_DECIMAL, PT_STRING):
            return self._read_string()
        if ptype == PT_NULL:
            return None
        raise ValueError(f"Unsupported NRBF PrimitiveTypeEnum: {ptype}")

    def _read_additional_type_info(self, btype: int) -> Any:
        if btype in (BT_PRIMITIVE, BT_PRIMITIVE_ARRAY):
            return self._read_u8()
        if btype == BT_SYSTEM_CLASS:
            return self._read_string()
        if btype == BT_CLASS:
            type_name = self._read_string()
            lib_id = self._read_i32()
            return (type_name, lib_id)
        if btype in (BT_STRING, BT_OBJECT, BT_OBJECT_ARRAY, BT_STRING_ARRAY):
            return None
        raise ValueError(f"Unsupported NRBF BinaryTypeEnum: {btype}")

    def _read_class_info(self) -> tuple[int, str, list[str]]:
        obj_id = self._read_i32()
        name = self._read_string()
        member_count = self._read_i32()
        member_names = [self._read_string() for _ in range(member_count)]
        return obj_id, name, member_names

    def _read_member_type_info(self, count: int) -> list[tuple[int, Any]]:
        btypes = [self._read_u8() for _ in range(count)]
        return [(bt, self._read_additional_type_info(bt)) for bt in btypes]

    def _read_member_values(self, cdef: _ClassDef) -> dict[str, Any]:
        fields: dict[str, Any] = {}
        if cdef.member_types is None:
            for name in cdef.member_names:
                fields[name] = self._read_value_record()
        else:
            for name, (bt, add_info) in zip(cdef.member_names, cdef.member_types):
                if bt == BT_PRIMITIVE:
                    fields[name] = self._read_primitive(add_info)
                else:
                    fields[name] = self._read_value_record()
        return fields

    def _read_object_array_items(self, count: int) -> list[Any]:
        items: list[Any] = []
        while len(items) < count:
            rec_type = self._read_u8()
            if rec_type == REC_OBJECT_NULL:
                items.append(None)
            elif rec_type == REC_OBJECT_NULL_MULTIPLE_256:
                n = self._read_u8()
                items.extend([None] * n)
            elif rec_type == REC_OBJECT_NULL_MULTIPLE:
                n = self._read_i32()
                items.extend([None] * n)
            else:
                items.append(self._read_record_body(rec_type))
        return items

    def _read_value_record(self) -> Any:
        while True:
            rec_type = self._read_u8()
            if rec_type == REC_BINARY_LIBRARY:
                lib_id = self._read_i32()
                self.libraries[lib_id] = self._read_string()
                continue
            return self._read_record_body(rec_type)

    def _read_record_body(self, rec_type: int) -> Any:
        if rec_type == REC_SERIALIZED_STREAM_HEADER:
            self.root_id = self._read_i32()
            _header_id = self._read_i32()
            _major = self._read_i32()
            _minor = self._read_i32()
            return None

        if rec_type == REC_BINARY_LIBRARY:
            lib_id = self._read_i32()
            self.libraries[lib_id] = self._read_string()
            return None

        if rec_type == REC_OBJECT_NULL:
            return None

        if rec_type == REC_MEMBER_REFERENCE:
            return NrbfRef(self._read_i32())

        if rec_type == REC_BINARY_OBJECT_STRING:
            obj_id = self._read_i32()
            val = self._read_string()
            self.objects[obj_id] = val
            return val

        if rec_type == REC_MEMBER_PRIMITIVE_TYPED:
            ptype = self._read_u8()
            return self._read_primitive(ptype)

        if rec_type == REC_SYSTEM_CLASS_WITH_MEMBERS:
            obj_id, name, member_names = self._read_class_info()
            cdef = _ClassDef(name, member_names, None)
            self.class_defs[obj_id] = cdef
            obj = NrbfObject(name, self._read_member_values(cdef))
            self.objects[obj_id] = obj
            return obj

        if rec_type == REC_CLASS_WITH_MEMBERS:
            obj_id, name, member_names = self._read_class_info()
            _lib_id = self._read_i32()
            cdef = _ClassDef(name, member_names, None)
            self.class_defs[obj_id] = cdef
            obj = NrbfObject(name, self._read_member_values(cdef))
            self.objects[obj_id] = obj
            return obj

        if rec_type == REC_SYSTEM_CLASS_WITH_MEMBERS_AND_TYPES:
            obj_id, name, member_names = self._read_class_info()
            mtypes = self._read_member_type_info(len(member_names))
            cdef = _ClassDef(name, member_names, mtypes)
            self.class_defs[obj_id] = cdef
            obj = NrbfObject(name, self._read_member_values(cdef))
            self.objects[obj_id] = obj
            return obj

        if rec_type == REC_CLASS_WITH_MEMBERS_AND_TYPES:
            obj_id, name, member_names = self._read_class_info()
            mtypes = self._read_member_type_info(len(member_names))
            _lib_id = self._read_i32()
            cdef = _ClassDef(name, member_names, mtypes)
            self.class_defs[obj_id] = cdef
            obj = NrbfObject(name, self._read_member_values(cdef))
            self.objects[obj_id] = obj
            return obj

        if rec_type == REC_CLASS_WITH_ID:
            obj_id = self._read_i32()
            meta_id = self._read_i32()
            cdef = self.class_defs[meta_id]
            obj = NrbfObject(cdef.name, self._read_member_values(cdef))
            self.objects[obj_id] = obj
            return obj

        if rec_type == REC_ARRAY_SINGLE_PRIMITIVE:
            obj_id = self._read_i32()
            length = self._read_i32()
            ptype = self._read_u8()
            if ptype == PT_BYTE:
                items: list[Any] = list(self.data[self.pos : self.pos + length])
                self.pos += length
            elif ptype in _PRIMITIVE_STRUCTS:
                fmt, size = _PRIMITIVE_STRUCTS[ptype]
                items = list(struct.unpack_from(f"<{length}{fmt[1]}", self.data, self.pos))
                self.pos += length * size
            else:
                items = [self._read_primitive(ptype) for _ in range(length)]
            arr = NrbfArray([length], items)
            self.objects[obj_id] = arr
            return arr

        if rec_type in (REC_ARRAY_SINGLE_OBJECT, REC_ARRAY_SINGLE_STRING):
            obj_id = self._read_i32()
            length = self._read_i32()
            items = self._read_object_array_items(length)
            arr = NrbfArray([length], items)
            self.objects[obj_id] = arr
            return arr

        if rec_type == REC_BINARY_ARRAY:
            obj_id = self._read_i32()
            arr_type = self._read_u8()
            rank = self._read_i32()
            lengths = [self._read_i32() for _ in range(rank)]
            if arr_type in (3, 4, 5):  # SingleOffset, JaggedOffset, RectangularOffset
                _lower_bounds = [self._read_i32() for _ in range(rank)]
            elem_btype = self._read_u8()
            elem_add_info = self._read_additional_type_info(elem_btype)
            total = math.prod(lengths)
            if elem_btype == BT_PRIMITIVE:
                if elem_add_info == PT_BYTE:
                    items = list(self.data[self.pos : self.pos + total])
                    self.pos += total
                elif elem_add_info in _PRIMITIVE_STRUCTS:
                    fmt, size = _PRIMITIVE_STRUCTS[elem_add_info]
                    items = list(struct.unpack_from(f"<{total}{fmt[1]}", self.data, self.pos))
                    self.pos += total * size
                else:
                    items = [self._read_primitive(elem_add_info) for _ in range(total)]
            else:
                items = self._read_object_array_items(total)
            arr = NrbfArray(lengths, items)
            self.objects[obj_id] = arr
            return arr

        raise ValueError(
            f"Unsupported NRBF record type {rec_type} at byte offset {self.pos - 1}"
        )

    def read_stream(self) -> Any:
        while self.pos < len(self.data):
            rec_type = self._read_u8()
            if rec_type == REC_MESSAGE_END:
                break
            self._read_record_body(rec_type)
        self._resolve_all()
        return self.objects[self.root_id]

    def _resolve_all(self) -> None:
        visited: set[int] = set()

        def resolve(val: Any) -> Any:
            if isinstance(val, NrbfRef):
                return self.objects[val.id_ref]
            if isinstance(val, NrbfObject):
                oid = id(val)
                if oid not in visited:
                    visited.add(oid)
                    for k, v in list(val.fields.items()):
                        val.fields[k] = resolve(v)
                return val
            if isinstance(val, NrbfArray):
                oid = id(val)
                if oid not in visited:
                    visited.add(oid)
                    for i, v in enumerate(val.items):
                        val.items[i] = resolve(v)
                return val
            return val

        for obj in list(self.objects.values()):
            resolve(obj)


# ---------------------------------------------------------------------------
# Campaign object graph -> `extract_campaigns.py` dictionary conversion
# ---------------------------------------------------------------------------

def _as_int(val: Any, default: int = 0) -> int:
    if val is None:
        return default
    if isinstance(val, NrbfObject):
        return int(val.fields.get("value__", default))
    return int(val)


def _as_float(val: Any, default: float = 0.0) -> float:
    if val is None:
        return default
    return float(val)


def _as_bool(val: Any, default: bool = False) -> bool:
    if val is None:
        return default
    return bool(val)


def _as_str(val: Any) -> str:
    if val is None:
        return ""
    return str(val)


def _as_list(val: Any) -> list[Any]:
    if val is None:
        return []
    if isinstance(val, NrbfArray):
        return list(val.items)
    if isinstance(val, NrbfObject):
        items = val.get("_items")
        size = _as_int(val.get("_size"), 0)
        if isinstance(items, NrbfArray):
            return list(items.items[:size])
        return []
    return list(val)


def _grid_point(val: Any) -> list[int] | None:
    if val is None:
        return None
    if isinstance(val, NrbfObject):
        return [_as_int(val.get("collumn"), 0), _as_int(val.get("row"), 0)]
    return None


def _grid_point_or_zero(val: Any) -> tuple[int, int]:
    pt = _grid_point(val)
    return (pt[0], pt[1]) if pt is not None else (0, 0)


def _convert_action(
    obj: NrbfObject,
    action_types: dict[int, str],
) -> dict:
    atype = _as_int(obj.get("type"), -1)
    a: dict[str, Any] = {
        "type": action_types.get(atype, f"Action{atype}"),
        "type_id": atype,
        "time_offset": round(_as_float(obj.get("timeOffset"), 0.0), 4),
        "only_hard": _as_bool(obj.get("onlyOnHardMode"), False),
        "name": _as_str(obj.get("name")),
    }
    if atype == 0:  # CameraMove
        col, row = _grid_point_or_zero(obj.get("targetPoint"))
        a["col"] = col
        a["row"] = row
        a["zoom"] = round(_as_float(obj.get("zoom"), 1.0), 4)
        a["time"] = round(_as_float(obj.get("time"), 1.0), 4)
        a["letterbox"] = _as_bool(obj.get("letterbox"), False)
        a["letterbox_amount"] = round(_as_float(obj.get("letterboxAmount"), 0.0), 4)
        a["hold_players"] = _as_bool(obj.get("holdPlayersInCutscene"), False)
        a["kill_offscreen"] = _as_bool(obj.get("killOffscreenPlayers"), False)
        a["smooth"] = _as_bool(obj.get("smootherCamMovement"), False)
        a["lock_x"] = _as_bool(obj.get("lockCameraX"), False)
        a["lock_y"] = _as_bool(obj.get("lockCameraY"), False)
        a["lock_zoom"] = _as_bool(obj.get("lockZoomLevel"), False)
        a["unlock_clamp"] = _as_bool(obj.get("unlockMapExtentsClaming"), False)
        a["hold_letterbox"] = _as_bool(obj.get("holdLetterBox"), False)
        a["rail"] = _as_bool(obj.get("rail"), False)
        a["allow_backwards"] = _as_bool(obj.get("allowBackwardsMovement"), False)
        a["pos_list"] = [
            list(_grid_point_or_zero(p)) for p in _as_list(obj.get("posList"))
        ]
        a["times"] = [round(_as_float(t), 4) for t in _as_list(obj.get("times"))]
        a["zooms"] = [round(_as_float(z), 4) for z in _as_list(obj.get("zooms"))]
    elif atype in (1, 3, 4):  # Explosion / Collapse / Burn
        col, row = _grid_point_or_zero(obj.get("targetPoint"))
        a["col"] = col
        a["row"] = row
        a["damage"] = _as_int(obj.get("damage"), 0)
    elif atype == 2:  # System
        a["player_num"] = _as_int(obj.get("playernum"), 0)
        a["text"] = _as_str(obj.get("text"))
        a["system_type"] = _as_int(obj.get("systemType"), 0)
    elif atype == 5:  # SpawnResource
        col, row = _grid_point_or_zero(obj.get("targetPoint"))
        a["col"] = col
        a["row"] = row
        a["resource"] = _as_str(obj.get("resourceName"))
        a["call_method"] = _as_str(obj.get("callMethod"))
        a["tag"] = _as_str(obj.get("newObjectTag"))
    elif atype == 6:  # SpawnMooks
        col, row = _grid_point_or_zero(obj.get("targetPoint"))
        a["col"] = col
        a["row"] = row
        a["mooks"] = _as_int(obj.get("mooksCount"), 0)
        a["suicide_mooks"] = _as_int(obj.get("mooksSuicideCount"), 0)
        a["tumble"] = _as_bool(obj.get("tumble"), False)
        a["parachute"] = _as_bool(obj.get("parachute"), False)
        a["is_alert"] = _as_bool(obj.get("isAlert"), False)
        a["is_on_fire"] = _as_bool(obj.get("isOnFire"), False)
        a["x_range"] = _as_int(obj.get("xRange"), 16)
        a["y_range"] = _as_int(obj.get("yRange"), 0)
        a["spawn_truck"] = _as_bool(obj.get("spawnTruck"), False)
        a["spawn_undead"] = _as_bool(obj.get("spawnUndead"), False)
        a["spawn_boomer"] = _as_bool(obj.get("spawnBoomer"), False)
        a["spawn_satan"] = _as_bool(obj.get("spawnSatan"), False)
    elif atype == 7:  # LevelEvent
        a["pos"] = _grid_point(obj.get("pos"))
        a["pos2"] = _grid_point(obj.get("pos2"))
        a["cutscene_num"] = _as_int(obj.get("cutsceneNumber"), 0)
        a["value1"] = round(_as_float(obj.get("value1"), 0.0), 4)
        a["value2"] = round(_as_float(obj.get("value2"), 0.0), 4)
        a["int1"] = _as_int(obj.get("integerValue1"), 0)
        a["fade_in_music"] = _as_bool(obj.get("fadeInMusic"), False)
        a["instant"] = _as_bool(obj.get("transitionInstantly"), True)
        a["target_heli"] = _as_bool(obj.get("targetHelicopter"), False)
        a["display_decimals"] = _as_bool(obj.get("displayDecimals"), False)
        a["trigger_name"] = _as_str(obj.get("triggerName"))
        a["level_action_type"] = _as_int(obj.get("levelActionType"), 0)
        a["cutscene"] = _as_int(obj.get("cutscene"), 0)
    elif atype == 8:  # Bombardment
        col, row = _grid_point_or_zero(obj.get("targetPoint"))
        a["col"] = col
        a["row"] = row
        a["repeat"] = _as_bool(obj.get("repeat"), False)
        a["fireball"] = _as_bool(obj.get("fireBall"), False)
        a["fireball_vertical"] = _as_bool(obj.get("fireBallVertical"), False)
        a["damage"] = _as_int(obj.get("damage"), 0)
    elif atype == 9:  # SpawnBlock
        col, row = _grid_point_or_zero(obj.get("targetPoint"))
        a["col"] = col
        a["row"] = row
        a["ground_type"] = _as_int(obj.get("groundType"), 26)
        a["disturbed"] = _as_bool(obj.get("disturbed"), False)
    elif atype == 10:  # Variable
        a["alter_by"] = round(_as_float(obj.get("alterByValue"), 1.0), 4)
        a["variable_name"] = _as_str(obj.get("variableName"))
        a["manipulation"] = _as_int(obj.get("manipulation"), 0)
    elif atype == 11:  # Weather
        a["weather"] = _as_int(obj.get("weatherType"), 0)
        a["rain"] = _as_int(obj.get("rainType"), 0)
        a["ambience"] = _as_int(obj.get("ambienceType"), 0)
    elif atype == 12:  # ExecuteFunction
        a["use_var"] = _as_bool(obj.get("useScriptedVariable"), False)
        a["on_bros"] = _as_bool(obj.get("callFunctionOnBros"), False)
        a["entity"] = _as_str(obj.get("entity"))
        a["function"] = _as_str(obj.get("function"))
        a["var_name"] = _as_str(obj.get("variableName"))
        a["param"] = _as_str(obj.get("parameter"))
    elif atype == 13:  # Character
        a["commanding_bros"] = _as_bool(obj.get("commandingBros"), False)
        a["character_tag"] = _as_str(obj.get("characterTag"))
        cmds = []
        for cmd in _as_list(obj.get("commands")):
            if not isinstance(cmd, NrbfObject):
                continue
            cmds.append({
                "target": _grid_point(cmd.get("target")),
                "variant": _as_int(cmd.get("variant"), 0),
                "max_time": round(_as_float(cmd.get("maxTime"), 5.0), 4),
                "cmd_type": _as_int(cmd.get("type"), 0),
                "ai_cmd": _as_int(cmd.get("aiCommandType"), 0),
            })
        a["commands"] = cmds
    elif atype == 14:  # AlienSpawn
        col, row = _grid_point_or_zero(obj.get("targetPoint"))
        a["col"] = col
        a["row"] = row
        a["spawn_rate"] = round(_as_float(obj.get("spawnRate"), 1.5), 4)
        a["spawn_count"] = _as_int(obj.get("spawnCount"), 3)
        a["face_huggers"] = _as_bool(obj.get("faceHuggers"), True)
        a["melters"] = _as_bool(obj.get("melters"), False)
        a["xenomorphs"] = _as_bool(obj.get("xenomorphs"), False)
        a["mosquitoes"] = _as_bool(obj.get("mosquitoes"), False)
        a["check_screen"] = _as_bool(obj.get("checkScreenExtents"), False)
        a["spawn_offscreen"] = _as_bool(obj.get("spawnOffScreen"), False)
        a["direction"] = _as_int(obj.get("direction"), 0)
    elif atype == 15:  # BroChange
        a["player_num"] = _as_int(obj.get("playerNumAffected"), 1)
        a["specials"] = _as_int(obj.get("specialsCount"), -1)
        a["lives"] = _as_int(obj.get("changeLives"), -1)
        a["hero_type"] = _as_int(obj.get("heroType"), 0)
    elif atype == 16:  # CallSandworm
        a["pos"] = _grid_point(obj.get("targetGridPoint"))
        a["direction"] = _as_int(obj.get("direction"), 0)
    elif atype == 17:  # MammothKopterCommand
        col, row = _grid_point_or_zero(obj.get("point"))
        a["col"] = col
        a["row"] = row
        a["speed"] = round(_as_float(obj.get("moveSpeed"), 0.0), 4)
        a["allow_ahead"] = _as_bool(obj.get("allowPlayerToMoveAhead"), False)
        a["cmd_type"] = _as_int(obj.get("commandType"), 0)
        a["pos_list"] = [
            list(_grid_point_or_zero(p)) for p in _as_list(obj.get("posList"))
        ]
    elif atype == 18:  # ChangeAvailableBros
        a["bros"] = [_as_int(b) for b in _as_list(obj.get("allowableHeros"))]
    elif atype == 20:  # Sandstorm
        a["start"] = _as_bool(obj.get("startSandStorm"), True)
        a["stop"] = _as_bool(obj.get("stopSandStorm"), False)
        a["direction"] = _as_int(obj.get("direction"), 0)
        a["delay"] = round(_as_float(obj.get("sandStormDelay"), 4.0), 4)
        a["force"] = _as_int(obj.get("sandStormForce"), 300)
        a["deadly"] = _as_bool(obj.get("startDeadlySandStorm"), False)
    elif atype == 21:  # RogueforceBombardmentChange
        a["start"] = _as_bool(obj.get("startBombardment"), False)
        a["stop"] = _as_bool(obj.get("stopBombardment"), True)
    else:
        raise ValueError(f"Unsupported NRBF TriggerActionType {atype} ({obj.class_name})")
    return a


def _convert_trigger(
    obj: NrbfObject,
    trigger_types: dict[int, str],
    action_types: dict[int, str],
) -> dict:
    use_cust_brot = _as_bool(obj.get("useCustomBrotality"), False)
    assert not use_cust_brot, "minBrotalityLevel is not ported"
    ttype = _as_int(obj.get("type"), 0)
    bl = list(_grid_point_or_zero(obj.get("bottomLeft")))
    ur = list(_grid_point_or_zero(obj.get("upperRight")))
    actions = [
        _convert_action(act, action_types)
        for act in _as_list(obj.get("actions"))
        if isinstance(act, NrbfObject)
    ]
    return {
        "type": trigger_types.get(ttype, f"Trigger{ttype}"),
        "type_id": ttype,
        "bottom_left": bl,
        "upper_right": ur,
        "start_enabled": _as_bool(obj.get("startEnabled"), True),
        "eval_value": round(_as_float(obj.get("evaluateAgainstValue"), 1.0), 4),
        "eval_smaller": _as_bool(obj.get("evaluateOnSmallerThan"), False),
        "is_terrain_empty": _as_bool(obj.get("isTerrainEmpty"), True),
        "enemy_death_freq": _as_int(obj.get("enemyDeathFrequency"), 0),
        "only_once": _as_bool(obj.get("onlyTriggerOnce"), False),
        "use_default_brotality": _as_bool(obj.get("useDefaultBrotality"), False),
        "name": _as_str(obj.get("name")),
        "variable_name": _as_str(obj.get("variableName")),
        "tag": _as_str(obj.get("tag")),
        "actions": actions,
    }


def _convert_doodad(
    obj: NrbfObject,
    doodad_names: dict[int, str],
    trigger_types: dict[int, str],
    action_types: dict[int, str],
) -> dict:
    col, row = _grid_point_or_zero(obj.get("position"))
    dtype = _as_int(obj.get("type"), 0)
    tr_obj = obj.get("triggerInfo")
    trigger = (
        _convert_trigger(tr_obj, trigger_types, action_types)
        if isinstance(tr_obj, NrbfObject)
        else None
    )
    return {
        "col": col,
        "row": row,
        "variation": _as_int(obj.get("variation"), -1),
        "only_hard": _as_bool(obj.get("onlyInHardMode"), False),
        "tag": _as_str(obj.get("tag")),
        "type_id": dtype,
        "type": doodad_names.get(dtype, f"Doodad{dtype}"),
        "trigger": trigger,
    }


def _convert_2d_terrain(arr: NrbfArray | None, w: int, h: int) -> list[list[int]]:
    grid = [[0] * w for _ in range(h)]
    if arr is None:
        return grid
    if len(arr.lengths) == 2:
        aw, ah = arr.lengths
        assert aw == w and ah == h, f"Terrain array shape {arr.lengths} != ({w}, {h})"
        items = arr.items
        idx = 0
        for x in range(w):
            for y in range(h):
                grid[y][x] = _as_int(items[idx], 0)
                idx += 1
    else:
        raise ValueError(f"Unexpected terrain array rank: {arr.lengths}")
    return grid


def _convert_map_data(
    obj: NrbfObject,
    doodad_names: dict[int, str],
    trigger_types: dict[int, str],
    action_types: dict[int, str],
) -> dict:
    w = _as_int(obj.get("Width"), 0)
    h = _as_int(obj.get("Height"), 0)
    fg = _convert_2d_terrain(obj.get("foregroundBlocks"), w, h)
    bg = _convert_2d_terrain(obj.get("backgroundBlocks"), w, h)
    triggers = [
        _convert_trigger(tr, trigger_types, action_types)
        for tr in _as_list(obj.get("TriggerList"))
        if isinstance(tr, NrbfObject)
    ]
    doodads = [
        _convert_doodad(d, doodad_names, trigger_types, action_types)
        for d in _as_list(obj.get("DoodadList"))
        if isinstance(d, NrbfObject)
    ]
    forced_bros = [_as_int(b) for b in _as_list(obj.get("forcedBros"))]
    bloom = _as_bool(obj.get("bloomEffect"), False)
    bloom_m = _as_float(obj.get("bloomEffectM"), 1.0)
    bloom_thresh = _as_float(obj.get("bloomThresholdM"), 1.0)
    return {
        "name": _as_str(obj.get("levelDescription")),
        "theme": _as_int(obj.get("theme"), 0),
        "theme_scene": _as_str(obj.get("themeScene")),
        "hero_spawn_mode": _as_int(obj.get("heroSpawnMode"), 0),
        "camera_follow_mode": _as_int(obj.get("cameraFollowMode"), 0),
        "music_type": _as_int(obj.get("musicType"), 0),
        "weather_type": _as_int(obj.get("weatherType"), 1),
        "ambience": _as_int(obj.get("ambience"), 0),
        "bloom": (round(bloom_m, 4), round(bloom_thresh, 4)) if bloom else None,
        "width": w,
        "height": h,
        "probs": {
            "regular_mook": round(_as_float(obj.get("regualrMookSpawnProbability"), 0.45), 4),
            "big_mook": round(_as_float(obj.get("bigMookSpawnProbability"), 0.15), 4),
            "suicide_mook": round(_as_float(obj.get("suicideMookSpawnProbability"), 0.2), 4),
            "riot_mook": round(_as_float(obj.get("riotShieldMookSpawnProbability"), 0.2), 4),
            "oil_barrel": round(_as_float(obj.get("oilBarrelSpawnProbability"), 0.5), 4),
            "propane": round(_as_float(obj.get("propaneTankSpawnProbability"), 0.4), 4),
            "acid_barrel": round(_as_float(obj.get("acidBarrelSpawnProbability"), 0.0), 4),
        },
        "ammo_crates": _as_bool(obj.get("spawnAmmoCrates"), True),
        "only_triggers_win": _as_bool(obj.get("onlyTriggersCanWinLevel"), False),
        "fg": fg,
        "bg": bg,
        "triggers": triggers,
        "doodads": doodads,
        "forced_bros": forced_bros,
    }


def load_campaign(
    raw: bytes,
    doodad_names: dict[int, str],
    trigger_types: dict[int, str],
    action_types: dict[int, str],
) -> dict:
    """Parse a v1 (`MAGIC_BINARY_V1 = 2424242410`) MS-NRBF Campaign TextAsset."""
    magic = struct.unpack_from("<I", raw, 0)[0]
    if magic != MAGIC_BINARY_V1:
        raise ValueError(f"Unexpected v1 campaign magic {magic:#x}")
    reader = NrbfReader(raw, offset=4)
    root = reader.read_stream()
    assert isinstance(root, NrbfObject) and root.class_name == "Campaign", (
        f"Unexpected NRBF root object: {root!r}"
    )
    levels = [
        _convert_map_data(lvl, doodad_names, trigger_types, action_types)
        for lvl in _as_list(root.get("levels"))
        if isinstance(lvl, NrbfObject)
    ]
    return {
        "name": _as_str(root.get("name")),
        "brodown_level": _as_int(root.get("brodownLevel"), -1),
        "levels": levels,
        "bytes_read": reader.pos,
        "bytes_total": len(raw),
    }
