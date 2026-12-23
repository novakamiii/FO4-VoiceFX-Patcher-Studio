#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""VoiceFX Patcher Studio - Fallout 4 armor scanner and RobCo INI builder.

Dependency: Python 3.10+ with Tkinter. No pip packages required.
"""
from __future__ import annotations

import json
import os
import queue
import re
import struct
import sys
import threading
import time
import traceback
import zlib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable, Iterable, Iterator

try:
    import tkinter as tk
    from tkinter import filedialog, messagebox, simpledialog, ttk
except Exception as exc:  # pragma: no cover - startup diagnostic
    raise SystemExit(
        "Tkinter is not installed for this Python interpreter.\n"
        "On Arch/CachyOS, install the Tk package (usually: sudo pacman -S tk), "
        "then run this application again.\n\n" + str(exc)
    )

APP_NAME = "VoiceFX Patcher Studio"
APP_VERSION = "1.0.0"
PLUGIN_EXTENSIONS = {".esp", ".esl", ".esm"}
ROBCO_ARMOR_RELATIVE = Path("F4SE") / "Plugins" / "RobCo_Patcher" / "armor"
RECORD_HEADER_SIZE = 24
GROUP_HEADER_SIZE = 24
COMPRESSED_RECORD_FLAG = 0x00040000
ESL_HEADER_FLAG = 0x00000200

# Official VoiceFX Framework profile IDs from its published armor-patching guide.
BUILTIN_PROFILES = [
    {"name": "Cloth", "edid": "VoiceFX_Cloth", "plugin": "VoiceFXFramework.esp", "form_id": "001001", "category": "Headwear", "description": "Bandana, scarf, or light cloth wrap; gentle muffling."},
    {"name": "Thick Cloth", "edid": "VoiceFX_Cloth_Thick", "plugin": "VoiceFXFramework.esp", "form_id": "001002", "category": "Headwear", "description": "Heavy fabric or padded wrap; noticeably smothered."},
    {"name": "Low Quality Gas Mask", "edid": "VoiceFX_GasMask_LowQuality", "plugin": "VoiceFXFramework.esp", "form_id": "001003", "category": "Gas masks", "description": "Heavily muffled gas mask without a voice diaphragm."},
    {"name": "Low Quality Gas Mask (VPU)", "edid": "VoiceFX_GasMask_LowQuality_VPU", "plugin": "VoiceFXFramework.esp", "form_id": "001004", "category": "Gas masks", "description": "Low-quality gas mask with voice projection unit."},
    {"name": "High Quality Gas Mask", "edid": "VoiceFX_GasMask_HighQuality", "plugin": "VoiceFXFramework.esp", "form_id": "001005", "category": "Gas masks", "description": "Well-made gas mask with a clear cavity tone."},
    {"name": "High Quality Gas Mask (VPU)", "edid": "VoiceFX_GasMask_HighQuality_VPU", "plugin": "VoiceFXFramework.esp", "form_id": "001006", "category": "Gas masks", "description": "High-grade mask with electronics; most intelligible mask chain."},
    {"name": "Helmet", "edid": "VoiceFX_Helmet", "plugin": "VoiceFXFramework.esp", "form_id": "001007", "category": "Headwear", "description": "Light helmet covering the mouth; boxed-in resonance."},
    {"name": "Flight Helmet", "edid": "VoiceFX_FlightHelmet", "plugin": "VoiceFXFramework.esp", "form_id": "001008", "category": "Headwear", "description": "Enclosed, padded helmet sound."},
    {"name": "Fish Bowl", "edid": "VoiceFX_FishBowl", "plugin": "VoiceFXFramework.esp", "form_id": "001009", "category": "Headwear", "description": "Sealed glass or dome helmet; hollow and resonant."},
    {"name": "Box", "edid": "VoiceFX_Box", "plugin": "VoiceFXFramework.esp", "form_id": "00100A", "category": "Headwear", "description": "Improvised box or covering; boxy, blunt sound."},
    {"name": "Metal Helmet", "edid": "VoiceFX_Helmet_Metal", "plugin": "VoiceFXFramework.esp", "form_id": "00100B", "category": "Headwear", "description": "Metal helmet; harder, more ringing cavity."},
    {"name": "Mask", "edid": "VoiceFX_Mask", "plugin": "VoiceFXFramework.esp", "form_id": "00100C", "category": "Masks", "description": "Generic rigid face covering; safe default."},
    {"name": "Respirator", "edid": "VoiceFX_Respirator", "plugin": "VoiceFXFramework.esp", "form_id": "00100D", "category": "Masks", "description": "Half-face respirator covering mouth and nose."},
    {"name": "T-51 Power Armor", "edid": "ma_T51_Helmet", "plugin": "Fallout4.esm", "form_id": "176ABF", "category": "Power armor", "description": "Dedicated T-51 power-armor helmet effect."},
    {"name": "T-60 Power Armor", "edid": "ma_T60_Helmet", "plugin": "Fallout4.esm", "form_id": "180FD8", "category": "Power armor", "description": "Dedicated T-60 power-armor helmet effect."},
    {"name": "X-01 Power Armor", "edid": "ma_X01_Helmet", "plugin": "Fallout4.esm", "form_id": "183194", "category": "Power armor", "description": "Dedicated X-01 power-armor helmet effect."},
    {"name": "Raider Power Armor", "edid": "ma_PA_Raider_Helmet", "plugin": "Fallout4.esm", "form_id": "18417D", "category": "Power armor", "description": "Dedicated Raider power-armor helmet effect."},
    {"name": "T-45 Power Armor", "edid": "ma_T45_Helmet", "plugin": "Fallout4.esm", "form_id": "197DEF", "category": "Power armor", "description": "Dedicated T-45 power-armor helmet effect."},
]


def decode_text(raw: bytes) -> str:
    raw = raw.split(b"\x00", 1)[0]
    if not raw:
        return ""
    for enc in ("utf-8", "cp1252"):
        try:
            return raw.decode(enc).strip()
        except UnicodeDecodeError:
            pass
    return raw.decode("latin-1", errors="replace").strip()


def iter_subrecords(data: bytes) -> Iterator[tuple[bytes, bytes]]:
    pos = 0
    extended_size: int | None = None
    while pos + 6 <= len(data):
        sig = data[pos:pos + 4]
        size = struct.unpack_from("<H", data, pos + 4)[0]
        pos += 6
        if sig == b"XXXX":
            if pos + 4 > len(data):
                raise ValueError("truncated XXXX subrecord")
            extended_size = struct.unpack_from("<I", data, pos)[0]
            pos += 4
            continue
        payload_size = extended_size if extended_size is not None else size
        extended_size = None
        end = pos + payload_size
        if end > len(data):
            raise ValueError(f"{sig!r} subrecord exceeds record boundary")
        yield sig, data[pos:end]
        pos = end
    if pos != len(data) and any(data[pos:]):
        raise ValueError("unexpected trailing bytes in subrecord data")


def decode_record_fields(payload: bytes, flags: int) -> tuple[str, str]:
    if flags & COMPRESSED_RECORD_FLAG:
        if len(payload) < 4:
            raise ValueError("compressed record has no size prefix")
        expected = struct.unpack_from("<I", payload, 0)[0]
        payload = zlib.decompress(payload[4:])
        if len(payload) != expected:
            raise ValueError(f"compressed record size mismatch ({len(payload)} != {expected})")
    edid = ""
    full = ""
    for sig, data in iter_subrecords(payload):
        if sig == b"EDID" and not edid:
            edid = decode_text(data)
        elif sig == b"FULL" and not full:
            # Localized plugins store a 4-byte string-table ID in FULL.
            if len(data) != 4:
                full = decode_text(data)
    return edid, full


@dataclass
class PluginRecord:
    signature: str
    raw_form_id: int
    local_form_id: str
    editor_id: str
    display_name: str

    @property
    def searchable(self) -> str:
        return f"{self.editor_id} {self.display_name}".casefold()

    @property
    def label(self) -> str:
        return self.display_name or self.editor_id or "<unnamed record>"


@dataclass
class ExistingArmorKeyword:
    armor_plugin: str
    armor_form_id: str
    keyword_ref: str
    patch_plugin: str
    source: str
    mod_name: str
    active: bool | None = None

    @property
    def armor_key(self) -> str:
        return f"{self.armor_plugin.casefold()}|{self.armor_form_id.upper()}"


@dataclass
class ExistingRobCoRule:
    path: Path
    source: str
    mod_name: str
    active: bool | None
    line_number: int
    armor_refs: list[str]
    profile_refs: list[str]
    broad: bool
    raw_line: str

    @property
    def label(self) -> str:
        prefix = f"{self.mod_name}/" if self.mod_name else ""
        return f"{prefix}{self.path.name}:{self.line_number}"


@dataclass
class PluginInfo:
    path: Path
    source: str
    mod_name: str
    header_flags: int
    masters: list[str]
    records: list[PluginRecord] = field(default_factory=list)
    armor_keyword_refs: list[ExistingArmorKeyword] = field(default_factory=list)
    active: bool | None = None
    warning: str = ""

    @property
    def filename(self) -> str:
        return self.path.name

    @property
    def is_light(self) -> bool:
        return bool(self.header_flags & ESL_HEADER_FLAG)


def parse_plugin_header(data: bytes) -> tuple[int, list[str], int]:
    if len(data) < RECORD_HEADER_SIZE or data[:4] != b"TES4":
        raise ValueError("not a valid TES4 plugin")
    header_size = struct.unpack_from("<I", data, 4)[0]
    flags = struct.unpack_from("<I", data, 8)[0]
    end = RECORD_HEADER_SIZE + header_size
    if end > len(data):
        raise ValueError("invalid TES4 header size")
    masters: list[str] = []
    for sig, payload in iter_subrecords(data[RECORD_HEADER_SIZE:end]):
        if sig == b"MAST":
            masters.append(decode_text(payload))
    return flags, masters, end


def is_plugin_owned(raw_form_id: int, header_flags: int, master_count: int) -> bool:
    """Distinguish records created by this plugin from records it merely overrides."""
    local = raw_form_id & 0x00FFFFFF
    if header_flags & ESL_HEADER_FLAG:
        # FO4 light-plugin records use a compact 12-bit object ID (0x800-0xFFF).
        # The upper byte in the on-disk FormID still indexes this plugin's master list.
        # Requiring that byte to equal the master count excludes overridden master records.
        owner_index = (raw_form_id >> 24) & 0xFF
        return owner_index == (master_count & 0xFF) and 0x800 <= local <= 0xFFF
    return ((raw_form_id >> 24) & 0xFF) == (master_count & 0xFF)


def resolve_plugin_form_reference(raw_form_id: int, masters: list[str], plugin_name: str) -> str | None:
    """Resolve an on-disk FormID to its owning plugin and six-digit local ID."""
    owner_index = (raw_form_id >> 24) & 0xFF
    local_id = raw_form_id & 0x00FFFFFF
    if owner_index < len(masters):
        owner = masters[owner_index]
    elif owner_index == len(masters):
        owner = plugin_name
    else:
        return None
    return f"{owner}|{local_id:06X}"


def decode_subrecords(payload: bytes, flags: int) -> list[tuple[bytes, bytes]]:
    if flags & COMPRESSED_RECORD_FLAG:
        if len(payload) < 4:
            raise ValueError("compressed record has no size prefix")
        expected = struct.unpack_from("<I", payload, 0)[0]
        payload = zlib.decompress(payload[4:])
        if len(payload) != expected:
            raise ValueError(f"compressed record size mismatch ({len(payload)} != {expected})")
    return list(iter_subrecords(payload))


def parse_armor_keyword_refs(payload: bytes, flags: int, masters: list[str], plugin_name: str) -> list[str]:
    refs: list[str] = []
    for sig, subdata in decode_subrecords(payload, flags):
        if sig != b"KWDA":
            continue
        usable = len(subdata) - (len(subdata) % 4)
        for offset in range(0, usable, 4):
            raw_ref = struct.unpack_from("<I", subdata, offset)[0]
            ref = resolve_plugin_form_reference(raw_ref, masters, plugin_name)
            if ref:
                refs.append(ref)
    return refs


def parse_plugin(path: Path, source: str = "Folder", mod_name: str = "") -> PluginInfo:
    data = path.read_bytes()
    flags, masters, start = parse_plugin_header(data)
    info = PluginInfo(path=path, source=source, mod_name=mod_name, header_flags=flags, masters=masters)

    def walk(pos: int, limit: int) -> None:
        while pos + 8 <= limit:
            sig = data[pos:pos + 4]
            block_size = struct.unpack_from("<I", data, pos + 4)[0]
            if sig == b"GRUP":
                if block_size < GROUP_HEADER_SIZE or pos + block_size > limit:
                    raise ValueError(f"bad GRUP bounds at 0x{pos:X}")
                walk(pos + GROUP_HEADER_SIZE, pos + block_size)
                pos += block_size
                continue
            if block_size < 0 or pos + RECORD_HEADER_SIZE + block_size > limit:
                raise ValueError(f"record {sig!r} exceeds its group at 0x{pos:X}")
            rec_flags = struct.unpack_from("<I", data, pos + 8)[0]
            raw_form_id = struct.unpack_from("<I", data, pos + 12)[0]
            if sig in (b"ARMO", b"KYWD") and not (rec_flags & 0x20):
                payload = data[pos + RECORD_HEADER_SIZE:pos + RECORD_HEADER_SIZE + block_size]
                owned = is_plugin_owned(raw_form_id, flags, len(masters))
                if sig == b"ARMO":
                    target_ref = resolve_plugin_form_reference(raw_form_id, masters, path.name)
                    if target_ref:
                        armor_plugin, armor_form = target_ref.split("|", 1)
                        for keyword_ref in parse_armor_keyword_refs(payload, rec_flags, masters, path.name):
                            info.armor_keyword_refs.append(ExistingArmorKeyword(
                                armor_plugin=armor_plugin, armor_form_id=armor_form,
                                keyword_ref=keyword_ref, patch_plugin=path.name,
                                source=source, mod_name=mod_name,
                            ))
                # Only plugin-owned records belong in the editable record/profile lists.
                if owned:
                    edid, full = decode_record_fields(payload, rec_flags)
                    info.records.append(PluginRecord(
                        signature=sig.decode("ascii"), raw_form_id=raw_form_id,
                        local_form_id=f"{raw_form_id & 0x00FFFFFF:06X}",
                        editor_id=edid, display_name=full,
                    ))
            pos += RECORD_HEADER_SIZE + block_size
        if pos != limit and any(data[pos:limit]):
            raise ValueError(f"unexpected trailing data at 0x{pos:X}")

    walk(start, len(data))
    return info


def parse_plugins_txt(path: Path) -> set[str] | None:
    if not path.is_file():
        return None
    enabled = set()
    try:
        for raw in path.read_text(encoding="utf-8-sig", errors="replace").splitlines():
            line = raw.strip()
            if line.startswith("*"):
                enabled.add(line[1:].strip().casefold())
    except OSError:
        return None
    return enabled


def parse_modlist(path: Path) -> tuple[dict[str, int], set[str]]:
    priorities: dict[str, int] = {}
    enabled: set[str] = set()
    if not path.is_file():
        return priorities, enabled
    try:
        for index, raw in enumerate(path.read_text(encoding="utf-8-sig", errors="replace").splitlines()):
            line = raw.strip()
            if len(line) < 2 or line[0] not in "+-":
                continue
            name = line[1:].strip()
            priorities[name.casefold()] = index
            if line[0] == "+":
                enabled.add(name.casefold())
    except OSError:
        pass
    return priorities, enabled


def resolve_mo2_paths(selected: Path) -> tuple[Path, Path]:
    """Return (mods directory, profiles directory) from either an instance or mods path."""
    selected = selected.expanduser()
    if selected.name.casefold() == "mods":
        return selected, selected.parent / "profiles"
    mods = selected / "mods"
    profiles = selected / "profiles"
    if mods.is_dir() or profiles.is_dir():
        return (mods if mods.is_dir() else selected), profiles
    # A user may select the actual mods folder even when it has a nonstandard name.
    return selected, selected.parent / "profiles"


def discover_mo2_profiles(instance: Path) -> list[Path]:
    _mods, profiles = resolve_mo2_paths(instance)
    if not profiles.is_dir():
        return []
    return sorted((p for p in profiles.iterdir() if p.is_dir()), key=lambda p: p.name.casefold())


def resolve_game_data(game_path: Path) -> Path | None:
    p = game_path.expanduser()
    if not p.is_dir():
        return None
    if p.name.casefold() == "data":
        return p
    if (p / "Data").is_dir():
        return p / "Data"
    if any(f.suffix.casefold() in PLUGIN_EXTENSIONS for f in p.iterdir() if f.is_file()):
        return p
    return None


def walk_plugins(root: Path) -> Iterator[Path]:
    ignored = {".git", "__pycache__", "downloads", "cache", "overwrite"}
    for current, dirs, files in os.walk(root):
        dirs[:] = [d for d in dirs if d.casefold() not in ignored]
        for name in files:
            if Path(name).suffix.casefold() in PLUGIN_EXTENSIONS:
                yield Path(current) / name


@dataclass
class PluginCandidate:
    path: Path
    source: str
    mod_name: str
    priority: int
    active: bool | None
    mod_enabled: bool | None = None


def collect_plugin_candidates(
    mo2_instance: Path | None,
    profile_dir: Path | None,
    game_path: Path | None,
    extra_folder: Path | None,
    active_only: bool,
    progress: Callable[[str], None] | None = None,
) -> tuple[list[PluginInfo], list[str]]:
    """Resolve duplicate plugin files using MO2's virtual Data priority.

    MO2 Overwrite wins first, then the highest-priority enabled left-pane mod,
    then the physical Fallout 4 Data file, then an additional folder. Disabled
    MO2 mods are not treated as mounted when modlist.txt is available.
    """
    candidates: dict[str, list[PluginCandidate]] = {}
    warnings: list[str] = []
    active_plugins = parse_plugins_txt(profile_dir / "plugins.txt") if profile_dir else None
    modlist_path = profile_dir / "modlist.txt" if profile_dir else None
    modlist_available = bool(modlist_path and modlist_path.is_file())
    mod_priorities, enabled_mods = parse_modlist(modlist_path) if modlist_path else ({}, set())

    def plugin_enabled(filename: str) -> bool | None:
        return None if active_plugins is None else filename.casefold() in active_plugins

    def add_root(root: Path, source: str, *, mo2: bool = False,
                 mod_enabled_override: bool | None = None) -> None:
        if not root.is_dir():
            if source == "MO2":
                warnings.append(f"MO2 mods folder not found: {root}")
            return
        if progress:
            progress(f"Finding plugins in {root} ...")
        for path in walk_plugins(root):
            if mo2:
                try:
                    relative = path.relative_to(root)
                    mod_name = relative.parts[0] if len(relative.parts) > 1 else root.name
                except ValueError:
                    mod_name = path.parent.name
                mod_enabled = (mod_name.casefold() in enabled_mods) if modlist_available else None
                priority = mod_priorities.get(mod_name.casefold(), -1)
            else:
                mod_name = "Overwrite" if source == "MO2 Overwrite" else ""
                mod_enabled = mod_enabled_override
                priority = (max(mod_priorities.values(), default=-1) + 1
                            if source == "MO2 Overwrite" else -1)
            plugin_active = plugin_enabled(path.name)
            if mod_enabled is False:
                plugin_active = False
            candidates.setdefault(path.name.casefold(), []).append(
                PluginCandidate(path, source, mod_name, priority, plugin_active, mod_enabled)
            )

    mods_root: Path | None = None
    overwrite_root: Path | None = None
    if mo2_instance:
        mods_root, _profiles_root = resolve_mo2_paths(mo2_instance)
        add_root(mods_root, "MO2", mo2=True)
        overwrite_root = mods_root.parent / "overwrite"
        if overwrite_root.is_dir():
            add_root(overwrite_root, "MO2 Overwrite", mod_enabled_override=True)

    if game_path:
        data_root = resolve_game_data(game_path)
        if data_root:
            add_root(data_root, "Fallout 4 Data")
        else:
            warnings.append(f"Could not find a Data folder under: {game_path}")
    if extra_folder:
        add_root(extra_folder, "Additional folder")

    selected: list[PluginCandidate] = []
    for name, group in candidates.items():
        overwrite = [c for c in group if c.source == "MO2 Overwrite"]
        mo2_group = [c for c in group if c.source == "MO2"]
        data_group = [c for c in group if c.source == "Fallout 4 Data"]
        extra_group = [c for c in group if c.source == "Additional folder"]

        winner: PluginCandidate | None = None
        if overwrite:
            winner = sorted(overwrite, key=lambda c: str(c.path).casefold())[0]
        elif mo2_group:
            # A modlist is the source of truth for whether a left-pane mod is
            # mounted. Do not use disabled copies to shadow the physical Data file.
            mounted = ([c for c in mo2_group if c.mod_enabled is True]
                       if modlist_available else mo2_group)
            if mounted:
                winner = max(mounted, key=lambda c: (c.priority, str(c.path).casefold()))
            elif data_group:
                winner = sorted(data_group, key=lambda c: str(c.path).casefold())[0]
            elif not active_only:
                # No mounted/base copy exists. Keep one disabled candidate visible
                # for reference, but label it inactive and never treat it as active.
                winner = max(mo2_group, key=lambda c: (c.priority, str(c.path).casefold()))
        elif data_group:
            winner = sorted(data_group, key=lambda c: str(c.path).casefold())[0]
        elif extra_group:
            winner = sorted(extra_group, key=lambda c: str(c.path).casefold())[0]

        if winner is None:
            continue
        if active_only and winner.active is False:
            continue
        selected.append(winner)

        # Identical plugin filenames in enabled MO2 mods are ordinary MO2 file
        # conflicts. The left-pane priority winner is the one in the virtual Data
        # folder, so lower copies are silently shadowed instead of reported as errors.
        if len(group) > 1 and mo2_group and not modlist_available:
            warnings.append(
                f"MO2 priority could not be verified for duplicate plugin '{winner.path.name}' "
                f"because the selected profile has no modlist.txt. Fallback selected: {winner.path}"
            )

    infos: list[PluginInfo] = []
    total = len(selected)
    for i, candidate in enumerate(sorted(selected, key=lambda c: c.path.name.casefold()), 1):
        if progress:
            progress(f"Reading plugin {i}/{total}: {candidate.path.name}")
        try:
            info = parse_plugin(candidate.path, candidate.source, candidate.mod_name)
            info.active = candidate.active
            for ref in info.armor_keyword_refs:
                ref.active = candidate.active
            infos.append(info)
        except Exception as exc:
            warnings.append(f"Could not read {candidate.path}: {exc}")
    return infos, warnings


def _is_robco_armor_ini(path: Path) -> bool:
    parts = [part.casefold() for part in path.parts]
    for i in range(max(0, len(parts) - 3)):
        if parts[i:i + 4] == ["f4se", "plugins", "robco_patcher", "armor"]:
            return path.suffix.casefold() == ".ini"
    return False


def _normalize_form_ref(value: str) -> str:
    plugin, sep, form_id = value.strip().partition("|")
    if not sep:
        return ""
    form_id = form_id.strip().upper().removeprefix("0X")
    try:
        return f"{plugin.strip()}|{int(form_id, 16):06X}"
    except ValueError:
        return ""


def _ini_form_list(value: str) -> list[str]:
    values: list[str] = []
    for part in value.split(","):
        normalized = _normalize_form_ref(part)
        if normalized:
            values.append(normalized)
    return values


def parse_robco_armor_ini(path: Path, source: str, mod_name: str = "",
                          active: bool | None = None) -> list[ExistingRobCoRule]:
    """Read RobCo armor rules and retain explicit target/profile pairs or broad rules."""
    rules: list[ExistingRobCoRule] = []
    try:
        lines = path.read_text(encoding="utf-8-sig", errors="replace").splitlines()
    except OSError:
        return rules
    for number, raw in enumerate(lines, 1):
        line = raw.strip()
        if not line or line.startswith((";", "#", "//")):
            continue
        add_match = re.search(r"\bkeywordsToAdd\s*=\s*([^:]+)", line, re.IGNORECASE)
        if not add_match:
            continue
        profile_refs = _ini_form_list(add_match.group(1))
        if not profile_refs:
            continue
        armor_match = re.search(r"\bfilterByArmors\s*=\s*([^:]+)", line, re.IGNORECASE)
        armor_refs = _ini_form_list(armor_match.group(1)) if armor_match else []
        # A rule without explicit armor FormIDs can target many records via keyword,
        # mod-name, slot, or no filters at all. It must be treated as a potential conflict.
        rules.append(ExistingRobCoRule(
            path=path, source=source, mod_name=mod_name, active=active,
            line_number=number, armor_refs=armor_refs, profile_refs=profile_refs,
            broad=not bool(armor_refs), raw_line=line,
        ))
    return rules


def collect_robco_armor_configs(mo2_instance: Path | None, profile_dir: Path | None,
                                game_path: Path | None, extra_folder: Path | None
                                ) -> tuple[list[ExistingRobCoRule], list[str]]:
    """Scan the effective RobCo INI layer using MO2 priority where available."""
    discovered: list[tuple[Path, str, str, bool | None, str]] = []
    warnings: list[str] = []
    mods_root: Path | None = None
    enabled_mods: set[str] = set()
    priorities: dict[str, int] = {}
    modlist_path = profile_dir / "modlist.txt" if profile_dir else None
    modlist_available = bool(modlist_path and modlist_path.is_file())
    if modlist_path:
        priorities, enabled_mods = parse_modlist(modlist_path)

    if mo2_instance:
        mods_root, _profiles = resolve_mo2_paths(mo2_instance)
        if mods_root.is_dir():
            for mod_dir in (p for p in mods_root.iterdir() if p.is_dir()):
                active = (mod_dir.name.casefold() in enabled_mods) if modlist_available else None
                for ini in mod_dir.rglob("*.ini"):
                    if _is_robco_armor_ini(ini):
                        relative = str(ini.relative_to(mod_dir)).casefold()
                        discovered.append((ini, "MO2", mod_dir.name, active, relative))
            overwrite = mods_root.parent / "overwrite"
            if overwrite.is_dir():
                for ini in overwrite.rglob("*.ini"):
                    if _is_robco_armor_ini(ini):
                        relative = str(ini.relative_to(overwrite)).casefold()
                        discovered.append((ini, "MO2 Overwrite", "Overwrite", True, relative))

    game_data = resolve_game_data(game_path) if game_path else None
    if game_data:
        for ini in game_data.rglob("*.ini"):
            if _is_robco_armor_ini(ini):
                relative = str(ini.relative_to(game_data)).casefold()
                discovered.append((ini, "Fallout 4 Data", "", True, relative))

    if extra_folder and extra_folder.is_dir():
        for ini in extra_folder.rglob("*.ini"):
            if _is_robco_armor_ini(ini):
                relative = str(ini.relative_to(extra_folder)).casefold()
                discovered.append((ini, "Additional folder", "", None, relative))

    # Pick one effective VFS provider per relative INI path. Overwrite is the
    # highest-priority layer; then enabled MO2 mods by left-pane priority; then
    # the game's physical Data folder. Disabled mods do not shadow Data.
    grouped: dict[str, list[tuple[Path, str, str, bool | None, str]]] = {}
    extras: list[tuple[Path, str, str, bool | None, str]] = []
    for item in discovered:
        path, source, mod_name, active, relative = item
        if source == "Additional folder":
            extras.append(item)
        else:
            grouped.setdefault(relative, []).append(item)

    selected: list[tuple[Path, str, str, bool | None, str]] = []
    for relative, group in grouped.items():
        overwrite_items = [item for item in group if item[1] == "MO2 Overwrite"]
        mo2_items = [item for item in group if item[1] == "MO2"]
        data_items = [item for item in group if item[1] == "Fallout 4 Data"]
        winner = None
        if overwrite_items:
            winner = sorted(overwrite_items, key=lambda x: str(x[0]).casefold())[0]
        else:
            mounted = ([item for item in mo2_items if item[3] is True]
                       if modlist_available else mo2_items)
            if mounted:
                winner = max(mounted, key=lambda item: (priorities.get(item[2].casefold(), -1),
                                                        str(item[0]).casefold()))
            elif data_items:
                winner = sorted(data_items, key=lambda x: str(x[0]).casefold())[0]
            elif not modlist_available and mo2_items:
                winner = max(mo2_items, key=lambda item: (priorities.get(item[2].casefold(), -1),
                                                         str(item[0]).casefold()))
        if winner:
            selected.append(winner)
            if len(group) > 1 and mo2_items and not modlist_available:
                warnings.append(
                    f"MO2 priority could not be verified for duplicate RobCo INI '{relative}' "
                    "because the selected profile has no modlist.txt."
                )
    selected.extend(extras)

    rules: list[ExistingRobCoRule] = []
    for path, source, mod_name, active, _relative in selected:
        rules.extend(parse_robco_armor_ini(path, source, mod_name, active))
    return rules, warnings


@dataclass
class AuditFinding:
    armor_key: str
    armor_name: str
    proposed_profile: Profile
    existing_profile: Profile | None
    source_label: str
    kind: str  # exact, broad
    same_profile: bool = False


@dataclass
class Profile:
    name: str
    edid: str
    plugin: str
    form_id: str
    category: str
    description: str = ""
    discovered: bool = False

    @property
    def key(self) -> str:
        return f"{self.plugin.casefold()}|{self.form_id.upper()}"

    @property
    def reference(self) -> str:
        return f"{self.plugin}|{self.form_id.upper()}"

    @property
    def display(self) -> str:
        return f"{self.name}  [{self.plugin}|{self.form_id.upper()}]"


def load_profiles(plugin_infos: list[PluginInfo]) -> list[Profile]:
    profiles: dict[str, Profile] = {}
    for item in BUILTIN_PROFILES:
        p = Profile(**item)
        profiles[p.key] = p
    for plugin in plugin_infos:
        for record in plugin.records:
            if record.signature != "KYWD" or not record.editor_id:
                continue
            edid = record.editor_id
            low = edid.casefold()
            if low.startswith("voicefx_"):
                # Dynamic VoiceFX keyword: discovered from the actual plugin file.
                if edid == "VoiceFXFramework":
                    continue
                name = edid.replace("VoiceFX_", "").replace("_", " ").strip()
                name = " ".join(part.capitalize() for part in name.split()) or edid
                profile = Profile(name, edid, plugin.filename, record.local_form_id,
                                  "Custom VoiceFX", "Discovered VoiceFX keyword in scanned plugin.", True)
                profiles[profile.key] = profile
            elif re.fullmatch(r"ma_.+_helmet", low):
                name = edid[3:-7].replace("_", " ").strip()
                profile = Profile(f"{name.upper()} Power Armor", edid, plugin.filename,
                                  record.local_form_id, "Power armor",
                                  "Discovered power-armor helmet keyword in scanned plugin.", True)
                profiles[profile.key] = profile
    return sorted(profiles.values(), key=lambda p: (p.category.casefold(), p.name.casefold(), p.plugin.casefold()))


@dataclass
class ArmorItem:
    plugin: str
    form_id: str
    name: str
    editor_id: str
    source: str
    mod_name: str
    active: bool | None
    suggestion: str | None
    record: PluginRecord

    @property
    def key(self) -> str:
        return f"{self.plugin.casefold()}|{self.form_id.upper()}"

    @property
    def searchable(self) -> str:
        return f"{self.name} {self.editor_id} {self.plugin} {self.mod_name}".casefold()


def suggest_profile(record: PluginRecord, plugin_name: str, profiles: list[Profile]) -> str | None:
    """Suggest a VoiceFX profile only for records that look like actual headwear.

    Deliberately avoid substring-only matches such as ``riot`` inside ``patriot``
    and avoid applying helmet effects to torso/limb armor merely because its set
    name contains ``Ranger`` or ``Riot``.
    """
    s = record.searchable

    # VoiceFX works from worn armor keywords, but a helmet profile belongs on
    # face/head-covering records, not on every piece in an armor set.
    headwear_patterns = (
        r"\bhelmet\b", r"\bhelm\b", r"\bheadgear\b", r"\bhood\b",
        r"\bmask\b", r"\brespirator\b", r"\bbalaclava\b",
        r"\bbandana\b", r"\bscarf\b", r"\bvisor\b", r"\bgoggles\b",
        r"\bhat\b", r"\bcap\b", r"\bface\s*cover(?:ing)?\b",
    )
    if not any(re.search(pattern, s) for pattern in headwear_patterns):
        return None

    def find(edid: str) -> str | None:
        p = next((p for p in profiles if p.edid.casefold() == edid.casefold()), None)
        return p.key if p else None

    # Resolve dedicated power-armor helmet profiles before generic headwear.
    pa_patterns = [
        (r"\b(?:t\s*[- ]?51|t51)\b", "ma_T51_Helmet"),
        (r"\b(?:t\s*[- ]?60|t60)\b", "ma_T60_Helmet"),
        (r"\b(?:t\s*[- ]?45|t45)\b", "ma_T45_Helmet"),
        (r"\b(?:x\s*[- ]?01|x01|apa|remnants|advanced\s+power\s+armor)\b", "ma_X01_Helmet"),
        (r"\braider\b", "ma_PA_Raider_Helmet"),
    ]
    is_pa = any(x in s for x in ("power armor", "power armour", "powerarmor", "apa", "remnants")) or bool(
        re.search(r"\b(?:t\s*[- ]?45|t\s*[- ]?51|t\s*[- ]?60|x\s*[- ]?01)\b", s)
    )
    if is_pa:
        for pattern, edid in pa_patterns:
            if re.search(pattern, s):
                return find(edid)
        # A headwear record clearly belonging to a PA set but with no known
        # generation is safer without an automatic profile suggestion.
        return None

    if any(re.search(pattern, s) for pattern in (r"\brespirator\b", r"\bhalf\s+mask\b")):
        return find("VoiceFX_Respirator")
    if re.search(r"\bgas\s*mask\b", s):
        return find("VoiceFX_GasMask_HighQuality") if any(
            token in s for token in ("high quality", "premium", "m45")
        ) else find("VoiceFX_GasMask_LowQuality")
    if any(re.search(pattern, s) for pattern in (r"\bbandana\b", r"\bscarf\b", r"\bcloth\s+wrap\b")):
        return find("VoiceFX_Cloth")
    if re.search(r"\bmask\b", s):
        return find("VoiceFX_Mask")
    if re.search(r"\bflight\s+helmet\b", s):
        return find("VoiceFX_FlightHelmet")
    if re.search(r"\bfish\s*bowl\b", s):
        return find("VoiceFX_FishBowl")
    if re.search(r"\bbox\s+helmet\b", s):
        return find("VoiceFX_Box")
    if any(re.search(pattern, s) for pattern in (r"\bmetal\b", r"\briot\b", r"\branger\b")):
        return find("VoiceFX_Helmet_Metal")
    return find("VoiceFX_Helmet")


def build_ini(assignments: dict[str, tuple[ArmorItem, Profile]],
              removals: dict[str, list[Profile]] | None = None,
              removal_targets: dict[str, tuple[ArmorItem, list[Profile]]] | None = None,
              all_profiles: list[Profile] | None = None) -> str:
    """Build rules for profile assignment/replacement and remove-only actions.

    `removals` removes known existing profiles before adding a new one.
    `removal_targets` removes the listed VoiceFX profile(s) from those armor records.
    """
    lines = [
        "; VoiceFX Patcher Studio generated RobCo Patcher configuration",
        f"; Generated by {APP_NAME} {APP_VERSION}",
        "; Requires VoiceFX Framework and RobCo Patcher.",
        "; Install at Data/F4SE/Plugins/RobCo_Patcher/armor/ or as an MO2 mod with that folder structure.",
        "; Armor references use plugin-local FormID suffixes as required by VoiceFX's guide.",
        "",
    ]
    actions: dict[str, tuple[ArmorItem, Profile | None, list[Profile]]] = {}
    for key, (armor, profile) in assignments.items():
        old_profiles = (removals or {}).get(key, [])
        actions[key] = (armor, profile, old_profiles)
    known_profiles = all_profiles or [Profile(**item) for item in BUILTIN_PROFILES]
    for key, (armor, selected_profiles) in (removal_targets or {}).items():
        # A remove-only action takes precedence over an assignment for the same target.
        actions[key] = (armor, None, selected_profiles or known_profiles)

    grouped: dict[str, list[tuple[ArmorItem, Profile | None, list[Profile]]]] = {}
    for armor, profile, old_profiles in actions.values():
        grouped.setdefault(armor.plugin, []).append((armor, profile, old_profiles))
    for plugin_name in sorted(grouped, key=str.casefold):
        lines.append(f"; {plugin_name}")
        for armor, profile, old_profiles in sorted(grouped[plugin_name], key=lambda x: int(x[0].form_id, 16)):
            safe_name = (armor.name or armor.editor_id).replace("\r", " ").replace("\n", " ")
            lines.append(f"; {safe_name} ({armor.editor_id or 'no EDID'})")
            rule = f"filterByArmors={armor.plugin}|{armor.form_id.upper()}"
            remove_refs = sorted(
                {p.reference for p in old_profiles if profile is None or p.key != profile.key},
                key=str.casefold,
            )
            if remove_refs:
                rule += ":keywordsToRemove=" + ",".join(remove_refs)
            if profile is not None:
                rule += f":keywordsToAdd={profile.plugin}|{profile.form_id.upper()}"
            lines.append(rule)
        lines.append("")
    return "\n".join(lines).rstrip() + "\n"


def find_existing_assignments(
    assignments: dict[str, tuple[ArmorItem, Profile]],
    plugin_infos: list[PluginInfo],
    profiles: list[Profile],
    robco_rules: list[ExistingRobCoRule],
) -> list[AuditFinding]:
    """Compare proposed targets with VoiceFX keywords already added by plugins/RobCo INIs."""
    profile_by_ref = {p.key.casefold(): p for p in profiles}
    exact: dict[str, list[tuple[Profile, str]]] = {}
    broad: dict[str, list[tuple[Profile, str]]] = {}

    for plugin in plugin_infos:
        if plugin.active is False:
            continue
        for existing in plugin.armor_keyword_refs:
            if existing.active is False:
                continue
            profile = profile_by_ref.get(_normalize_form_ref(existing.keyword_ref).casefold())
            if not profile:
                continue
            label = f"Plugin record: {existing.patch_plugin} ({existing.source}" + (
                f" / {existing.mod_name}" if existing.mod_name else "") + ")"
            exact.setdefault(existing.armor_key, []).append((profile, label))

    for rule in robco_rules:
        if rule.active is False:
            continue
        matched_profiles = [profile_by_ref.get(_normalize_form_ref(ref).casefold())
                            for ref in rule.profile_refs]
        matched_profiles = [p for p in matched_profiles if p]
        if not matched_profiles:
            continue
        if rule.armor_refs:
            for armor_ref in rule.armor_refs:
                normalized = _normalize_form_ref(armor_ref)
                if not normalized:
                    continue
                key = normalized.casefold()
                for profile in matched_profiles:
                    exact.setdefault(key, []).append((profile, f"RobCo INI: {rule.label}"))
        else:
            for profile in matched_profiles:
                broad.setdefault("*", []).append((profile, f"Potential broad RobCo INI rule: {rule.label}"))

    findings: list[AuditFinding] = []
    for key, (armor, proposed) in assignments.items():
        for existing_profile, source_label in exact.get(key, []):
            findings.append(AuditFinding(
                armor_key=key, armor_name=f"{armor.name} ({armor.plugin}|{armor.form_id})",
                proposed_profile=proposed, existing_profile=existing_profile,
                source_label=source_label, kind="exact",
                same_profile=(existing_profile.key == proposed.key),
            ))
        for existing_profile, source_label in broad.get("*", []):
            findings.append(AuditFinding(
                armor_key=key, armor_name=f"{armor.name} ({armor.plugin}|{armor.form_id})",
                proposed_profile=proposed, existing_profile=existing_profile,
                source_label=source_label, kind="broad",
                same_profile=(existing_profile.key == proposed.key),
            ))
    return findings


def find_removal_readd_risks(
    removal_targets: dict[str, tuple[ArmorItem, list[Profile]]],
    robco_rules: list[ExistingRobCoRule],
    profiles: list[Profile],
) -> list[tuple[ArmorItem, ExistingRobCoRule, str]]:
    """Find existing RobCo INIs that may add a profile back after a remove-only rule."""
    profile_keys = {p.key.casefold(): p for p in profiles}
    risks: list[tuple[ArmorItem, ExistingRobCoRule, str]] = []
    for armor, _removing_profiles in removal_targets.values():
        for rule in robco_rules:
            if rule.active is False:
                continue
            active_profiles = [profile_keys.get(_normalize_form_ref(ref).casefold())
                               for ref in rule.profile_refs]
            active_profiles = [profile for profile in active_profiles if profile]
            if not active_profiles:
                continue
            exact_match = any(_normalize_form_ref(ref).casefold() == armor.key.casefold()
                              for ref in rule.armor_refs)
            if exact_match:
                risks.append((armor, rule, ", ".join(sorted({p.name for p in active_profiles}))))
            elif rule.broad:
                risks.append((armor, rule, "broad rule: " + ", ".join(sorted({p.name for p in active_profiles}))))
    return risks


class VoiceFXStudio(tk.Tk):
    def __init__(self) -> None:
        super().__init__()
        self.title(f"{APP_NAME} {APP_VERSION}")
        self.geometry("1280x820")
        self.minsize(980, 640)
        self.option_add("*Font", "TkDefaultFont 10")
        self.configure(padx=10, pady=8)

        self.mo2_instance_var = tk.StringVar()
        self.profile_var = tk.StringVar()
        self.game_path_var = tk.StringVar()
        self.extra_path_var = tk.StringVar()
        self.active_only_var = tk.BooleanVar(value=False)
        self.helmet_only_var = tk.BooleanVar(value=True)
        self.search_var = tk.StringVar()
        self.profile_search_var = tk.StringVar()
        self.profile_category_var = tk.StringVar(value="All categories")
        self.status_var = tk.StringVar(value="Choose an MO2 instance and/or Fallout 4 folder, then scan.")
        self.count_var = tk.StringVar(value="No plugins scanned")
        self.selected_profile_var = tk.StringVar(value="No profile selected")

        self.plugin_infos: list[PluginInfo] = []
        self.armor_items: list[ArmorItem] = []
        self.profiles: list[Profile] = load_profiles([])
        self.assignments: dict[str, tuple[ArmorItem, Profile]] = {}
        self.removal_targets: dict[str, tuple[ArmorItem, list[Profile]]] = {}
        self.warnings: list[str] = []
        self.existing_robco_rules: list[ExistingRobCoRule] = []
        self.audit_findings: list[AuditFinding] = []
        self.mo2_profiles: list[Path] = []
        self._scan_thread: threading.Thread | None = None
        self._scan_queue: queue.Queue = queue.Queue()
        self._cancel_scan = threading.Event()
        self.visible_iids: set[str] = set()
        self._iid_to_item: dict[str, ArmorItem] = {}
        self._iid_to_profile: dict[str, Profile] = {}
        self._build_ui()
        self._restore_settings()
        self.protocol("WM_DELETE_WINDOW", self._on_close)

    def _build_ui(self) -> None:
        style = ttk.Style(self)
        try:
            style.theme_use("clam")
        except tk.TclError:
            pass
        style.configure("Title.TLabel", font=("TkDefaultFont", 16, "bold"))
        style.configure("Subtle.TLabel", foreground="#666666")
        style.configure("Treeview", rowheight=25)
        style.configure("Treeview.Heading", font=("TkDefaultFont", 9, "bold"))

        header = ttk.Frame(self)
        header.pack(fill="x", pady=(0, 8))
        ttk.Label(header, text="VoiceFX Patcher Studio", style="Title.TLabel").pack(side="left")
        ttk.Label(header, text="Fallout 4 · MO2 · RobCo Patcher", style="Subtle.TLabel").pack(side="left", padx=14, pady=(5, 0))
        ttk.Button(header, text="About / Help", command=self._show_help).pack(side="right")

        source_box = ttk.LabelFrame(self, text="Scan sources")
        source_box.pack(fill="x", pady=(0, 8))
        source_box.columnconfigure(1, weight=1)
        ttk.Label(source_box, text="MO2 instance:").grid(row=0, column=0, sticky="w", padx=7, pady=4)
        ttk.Entry(source_box, textvariable=self.mo2_instance_var).grid(row=0, column=1, sticky="ew", padx=6, pady=4)
        ttk.Button(source_box, text="Browse…", command=self._browse_mo2).grid(row=0, column=2, padx=6, pady=4)
        ttk.Label(source_box, text="MO2 profile:").grid(row=1, column=0, sticky="w", padx=7, pady=4)
        self.profile_combo = ttk.Combobox(source_box, textvariable=self.profile_var, state="readonly", width=36)
        self.profile_combo.grid(row=1, column=1, sticky="w", padx=6, pady=4)
        self.profile_combo.bind("<<ComboboxSelected>>", lambda _e: self._save_settings())
        ttk.Button(source_box, text="Refresh profiles", command=self._refresh_mo2_profiles).grid(row=1, column=2, padx=6, pady=4)
        ttk.Label(source_box, text="Fallout 4 folder:").grid(row=2, column=0, sticky="w", padx=7, pady=4)
        ttk.Entry(source_box, textvariable=self.game_path_var).grid(row=2, column=1, sticky="ew", padx=6, pady=4)
        ttk.Button(source_box, text="Browse…", command=self._browse_game).grid(row=2, column=2, padx=6, pady=4)
        ttk.Label(source_box, text="Additional plugin folder:").grid(row=3, column=0, sticky="w", padx=7, pady=4)
        ttk.Entry(source_box, textvariable=self.extra_path_var).grid(row=3, column=1, sticky="ew", padx=6, pady=4)
        ttk.Button(source_box, text="Browse…", command=self._browse_extra).grid(row=3, column=2, padx=6, pady=4)
        source_controls = ttk.Frame(source_box)
        source_controls.grid(row=4, column=0, columnspan=3, sticky="ew", padx=7, pady=(1, 6))
        ttk.Checkbutton(source_controls, text="Only scan plugins enabled in the selected MO2 profile", variable=self.active_only_var).pack(side="left")
        ttk.Button(source_controls, text="Scan plugins", command=self._start_scan).pack(side="right")

        split = ttk.Panedwindow(self, orient="horizontal")
        split.pack(fill="both", expand=True)
        left = ttk.Frame(split)
        right = ttk.Frame(split, width=340)
        split.add(left, weight=4)
        split.add(right, weight=2)

        filterbar = ttk.Frame(left)
        filterbar.pack(fill="x", pady=(0, 5))
        ttk.Label(filterbar, text="Armor records").pack(side="left")
        ttk.Label(filterbar, text="Search:").pack(side="left", padx=(12, 4))
        search_entry = ttk.Entry(filterbar, textvariable=self.search_var)
        search_entry.pack(side="left", fill="x", expand=True)
        search_entry.bind("<KeyRelease>", lambda _e: self._refresh_table())
        ttk.Checkbutton(filterbar, text="Helmet-like only", variable=self.helmet_only_var, command=self._refresh_table).pack(side="left", padx=8)
        ttk.Button(filterbar, text="Select visible", command=self._select_visible).pack(side="right", padx=(3, 0))
        ttk.Button(filterbar, text="Clear selection", command=self._clear_selection).pack(side="right", padx=3)

        table_frame = ttk.Frame(left)
        table_frame.pack(fill="both", expand=True)
        cols = ("armor", "plugin", "formid", "profile", "status", "source")
        self.tree = ttk.Treeview(table_frame, columns=cols, show="headings", selectmode="extended")
        for col, title, width in [
            ("armor", "Armor / EditorID", 270), ("plugin", "Plugin", 180),
            ("formid", "Local FormID", 90), ("profile", "VoiceFX profile", 190),
            ("status", "Plugin status", 85), ("source", "Source", 105),
        ]:
            self.tree.heading(col, text=title)
            self.tree.column(col, width=width, minwidth=60, stretch=(col in ("armor", "profile")))
        yscroll = ttk.Scrollbar(table_frame, orient="vertical", command=self.tree.yview)
        xscroll = ttk.Scrollbar(table_frame, orient="horizontal", command=self.tree.xview)
        self.tree.configure(yscrollcommand=yscroll.set, xscrollcommand=xscroll.set)
        self.tree.grid(row=0, column=0, sticky="nsew")
        yscroll.grid(row=0, column=1, sticky="ns")
        xscroll.grid(row=1, column=0, sticky="ew")
        table_frame.rowconfigure(0, weight=1)
        table_frame.columnconfigure(0, weight=1)
        self.tree.bind("<<TreeviewSelect>>", self._on_record_select)
        self.tree.bind("<Double-1>", self._on_record_double_click)

        assignment_bar = ttk.Frame(left)
        assignment_bar.pack(fill="x", pady=6)
        ttk.Button(assignment_bar, text="Assign selected to profile →", command=self._assign_selected).pack(side="left")
        ttk.Button(assignment_bar, text="Auto-assign suggestions", command=self._auto_assign).pack(side="left", padx=5)
        ttk.Button(assignment_bar, text="Remove selected profile", command=self._remove_selected_profile).pack(side="left", padx=5)
        ttk.Button(assignment_bar, text="Remove all VoiceFX", command=self._remove_voicefx_selected).pack(side="left")
        ttk.Button(assignment_bar, text="Clear action", command=self._clear_assignments).pack(side="left", padx=5)

        # Right: searchable, categorized profile picker.
        profile_box = ttk.LabelFrame(right, text="VoiceFX profile picker")
        profile_box.pack(fill="both", expand=True)
        ttk.Label(profile_box, text="Search profiles (type to filter):").pack(anchor="w", padx=7, pady=(7, 3))
        psearch = ttk.Entry(profile_box, textvariable=self.profile_search_var)
        psearch.pack(fill="x", padx=7)
        psearch.bind("<KeyRelease>", lambda _e: self._refresh_profiles_list())
        catrow = ttk.Frame(profile_box)
        catrow.pack(fill="x", padx=7, pady=5)
        ttk.Label(catrow, text="Category:").pack(side="left")
        self.category_combo = ttk.Combobox(catrow, textvariable=self.profile_category_var, state="readonly", values=["All categories"], width=22)
        self.category_combo.pack(side="left", padx=5, fill="x", expand=True)
        self.category_combo.bind("<<ComboboxSelected>>", lambda _e: self._refresh_profiles_list())
        list_frame = ttk.Frame(profile_box)
        list_frame.pack(fill="both", expand=True, padx=7, pady=(0, 5))
        self.profile_list = tk.Listbox(list_frame, height=13, exportselection=False, activestyle="dotbox")
        psb = ttk.Scrollbar(list_frame, orient="vertical", command=self.profile_list.yview)
        self.profile_list.configure(yscrollcommand=psb.set)
        self.profile_list.pack(side="left", fill="both", expand=True)
        psb.pack(side="right", fill="y")
        self.profile_list.bind("<<ListboxSelect>>", self._on_profile_select)
        self.profile_list.bind("<Double-Button-1>", lambda _e: self._assign_selected())
        self.profile_detail = tk.Text(profile_box, height=5, wrap="word", state="disabled", relief="flat", background=self.cget("background"))
        self.profile_detail.pack(fill="x", padx=7, pady=(0, 6))
        ttk.Button(profile_box, text="Add custom keyword profile…", command=self._add_custom_profile).pack(fill="x", padx=7, pady=(0, 7))

        output_box = ttk.LabelFrame(right, text="Export")
        output_box.pack(fill="x", pady=(8, 0))
        self.assignment_count = ttk.Label(output_box, text="0 armor records assigned")
        self.assignment_count.pack(anchor="w", padx=7, pady=(7, 3))
        ttk.Button(output_box, text="Audit existing VoiceFX patches…", command=self._show_audit).pack(fill="x", padx=7, pady=3)
        ttk.Button(output_box, text="Create MO2-ready patch mod…", command=self._export_mo2_mod).pack(fill="x", padx=7, pady=3)
        ttk.Button(output_box, text="Save RobCo INI as…", command=self._export_ini).pack(fill="x", padx=7, pady=3)
        ttk.Label(output_box, text="Output path: Data/F4SE/Plugins/RobCo_Patcher/armor/", style="Subtle.TLabel").pack(anchor="w", padx=7, pady=(3, 7))

        bottom = ttk.Frame(self)
        bottom.pack(fill="x", pady=(7, 0))
        ttk.Label(bottom, textvariable=self.status_var).pack(side="left", fill="x", expand=True)
        self.progress = ttk.Progressbar(bottom, mode="indeterminate", length=160)
        self.progress.pack(side="right", padx=5)
        ttk.Label(bottom, textvariable=self.count_var).pack(side="right", padx=6)
        self._refresh_profiles_list()

    def _settings_path(self) -> Path:
        """Return a per-user settings path on Windows and Linux."""
        if os.name == "nt":
            appdata = os.environ.get("APPDATA") or os.environ.get("LOCALAPPDATA")
            base = Path(appdata) if appdata else Path.home() / "AppData" / "Roaming"
            return base / "VoiceFX Patcher Studio" / "settings.json"
        return Path.home() / ".config" / "voicefx-patcher-studio" / "settings.json"

    def _restore_settings(self) -> None:
        try:
            data = json.loads(self._settings_path().read_text(encoding="utf-8"))
            self.mo2_instance_var.set(data.get("mo2_instance", ""))
            self.game_path_var.set(data.get("game_path", ""))
            self.extra_path_var.set(data.get("extra_path", ""))
            self.profile_var.set(data.get("profile", ""))
            self.active_only_var.set(bool(data.get("active_only", False)))
            self._refresh_mo2_profiles()
        except Exception:
            pass

    def _save_settings(self) -> None:
        try:
            p = self._settings_path()
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text(json.dumps({
                "mo2_instance": self.mo2_instance_var.get(), "game_path": self.game_path_var.get(),
                "extra_path": self.extra_path_var.get(), "profile": self.profile_var.get(),
                "active_only": self.active_only_var.get(),
            }, indent=2), encoding="utf-8")
        except OSError:
            pass

    def _on_close(self) -> None:
        self._save_settings()
        self.destroy()

    def _browse_mo2(self) -> None:
        path = filedialog.askdirectory(title="Select the MO2 instance folder (the folder containing mods/ and profiles/)")
        if path:
            self.mo2_instance_var.set(path)
            self._refresh_mo2_profiles()
            self._save_settings()

    def _refresh_mo2_profiles(self) -> None:
        instance_text = self.mo2_instance_var.get().strip()
        self.mo2_profiles = discover_mo2_profiles(Path(instance_text)) if instance_text else []
        names = [p.name for p in self.mo2_profiles]
        self.profile_combo.configure(values=names)
        current = self.profile_var.get()
        if current not in names:
            self.profile_var.set(names[0] if names else "")
        if not names and instance_text:
            self.status_var.set("No MO2 profiles/ folder found. You can still scan the selected folders.")

    def _browse_game(self) -> None:
        path = filedialog.askdirectory(title="Select the Fallout 4 game root or Data folder")
        if path:
            self.game_path_var.set(path)
            self._save_settings()

    def _browse_extra(self) -> None:
        path = filedialog.askdirectory(title="Select an additional folder containing ESP/ESL/ESM files")
        if path:
            self.extra_path_var.set(path)
            self._save_settings()

    def _selected_profile_dir(self) -> Path | None:
        instance = self.mo2_instance_var.get().strip()
        profile_name = self.profile_var.get().strip()
        if not instance or not profile_name:
            return None
        _mods, profiles = resolve_mo2_paths(Path(instance))
        candidate = profiles / profile_name
        return candidate if candidate.is_dir() else None

    def _start_scan(self) -> None:
        if self._scan_thread and self._scan_thread.is_alive():
            self._cancel_scan.set()
            self.status_var.set("Cancelling current scan…")
            return
        mo2_text = self.mo2_instance_var.get().strip()
        game_text = self.game_path_var.get().strip()
        extra_text = self.extra_path_var.get().strip()
        if not any((mo2_text, game_text, extra_text)):
            messagebox.showwarning(APP_NAME, "Choose at least one scan source first.")
            return
        self._save_settings()
        self._cancel_scan.clear()
        self.progress.start(10)
        self.status_var.set("Scanning plugin folders…")
        self.count_var.set("Working…")
        self._scan_thread = threading.Thread(target=self._scan_worker, args=(
            Path(mo2_text) if mo2_text else None,
            self._selected_profile_dir(),
            Path(game_text) if game_text else None,
            Path(extra_text) if extra_text else None,
            self.active_only_var.get(),
        ), daemon=True)
        self._scan_thread.start()
        self.after(100, self._poll_scan_queue)

    def _scan_worker(self, mo2: Path | None, profile: Path | None, game: Path | None,
                     extra: Path | None, active_only: bool) -> None:
        try:
            def progress(msg: str) -> None:
                self._scan_queue.put(("progress", msg))
            infos, warnings = collect_plugin_candidates(mo2, profile, game, extra, active_only, progress)
            robco_rules, robco_warnings = collect_robco_armor_configs(mo2, profile, game, extra)
            warnings.extend(robco_warnings)
            self._scan_queue.put(("done", infos, warnings, robco_rules))
        except Exception as exc:
            self._scan_queue.put(("error", f"{exc}\n{traceback.format_exc()}"))

    def _poll_scan_queue(self) -> None:
        try:
            while True:
                item = self._scan_queue.get_nowait()
                if item[0] == "progress":
                    self.status_var.set(item[1])
                elif item[0] == "done":
                    self.progress.stop()
                    self.plugin_infos = item[1]
                    self.warnings = item[2]
                    self.existing_robco_rules = item[3]
                    self._finish_scan()
                    return
                elif item[0] == "error":
                    self.progress.stop()
                    self.status_var.set("Scan failed.")
                    messagebox.showerror(APP_NAME, item[1])
                    return
        except queue.Empty:
            pass
        if self._scan_thread and self._scan_thread.is_alive():
            self.after(120, self._poll_scan_queue)

    def _finish_scan(self) -> None:
        previous_assignments = {key: profile for key, (_old_item, profile) in self.assignments.items()}
        previous_removals = {key: [profile.key for profile in profiles]
                             for key, (_old_item, profiles) in self.removal_targets.items()}
        self.armor_items = []
        for plugin in self.plugin_infos:
            for record in plugin.records:
                if record.signature != "ARMO":
                    continue
                self.armor_items.append(ArmorItem(
                    plugin=plugin.filename, form_id=record.local_form_id,
                    name=record.label, editor_id=record.editor_id,
                    source=plugin.source, mod_name=plugin.mod_name,
                    active=plugin.active, suggestion=None, record=record,
                ))
        self.profiles = load_profiles(self.plugin_infos)
        # Rebind surviving assignments to the freshly scanned record/profile objects.
        armor_by_key = {item.key: item for item in self.armor_items}
        profile_by_key = {profile.key: profile for profile in self.profiles}
        self.assignments = {
            key: (armor_by_key[key], profile_by_key[profile.key])
            for key, profile in previous_assignments.items()
            if key in armor_by_key and profile.key in profile_by_key
        }
        self.removal_targets = {
            key: (armor_by_key[key], [profile_by_key[pkey] for pkey in profile_keys if pkey in profile_by_key])
            for key, profile_keys in previous_removals.items() if key in armor_by_key
        }
        # Attach profile suggestions after newly discovered VoiceFX keywords have been loaded.
        for item in self.armor_items:
            item.suggestion = suggest_profile(item.record, item.plugin, self.profiles)
        self._refresh_profiles_list()
        self._refresh_table()
        self.count_var.set(f"{len(self.plugin_infos)} plugins · {len(self.armor_items)} ARMO · {len(self.existing_robco_rules)} existing RobCo rules")
        self.status_var.set(f"Scan complete. {len(self.plugin_infos)} plugins, {len(self.armor_items)} plugin-owned armor records, and {len(self.existing_robco_rules)} existing VoiceFX-capable RobCo rules found.")
        if self.warnings:
            summary = "\n".join(self.warnings[:15])
            if len(self.warnings) > 15:
                summary += f"\n…and {len(self.warnings) - 15} more warnings."
            messagebox.showwarning("Scan warnings", summary)

    def _is_helmet_candidate(self, item: ArmorItem) -> bool:
        return bool(re.search(r"\b(?:helm(?:et)?|headgear|mask|respirator|bandana|scarf|visor|faceplate)\b", item.searchable))

    def _refresh_table(self) -> None:
        if not hasattr(self, "tree"):
            return
        self.tree.delete(*self.tree.get_children())
        self.visible_iids.clear()
        self._iid_to_item.clear()
        needle = self.search_var.get().casefold().strip()
        count = 0
        for item in self.armor_items:
            if self.helmet_only_var.get() and not self._is_helmet_candidate(item):
                continue
            if needle and needle not in item.searchable and needle not in item.form_id.casefold():
                continue
            profile = self.assignments.get(item.key, (None, None))[1]
            if item.key in self.removal_targets:
                _target, removing = self.removal_targets[item.key]
                if len(removing) >= len(self.profiles):
                    ptext = "REMOVE all VoiceFX"
                else:
                    ptext = "REMOVE: " + ", ".join(p.name for p in removing)
            elif profile:
                ptext = profile.name
            elif item.suggestion:
                suggested = next((p for p in self.profiles if p.key == item.suggestion), None)
                ptext = f"Suggested: {suggested.name}" if suggested else "Suggested"
            else:
                ptext = "—"
            state = "Enabled" if item.active is True else ("Inactive" if item.active is False else "Unknown")
            iid = f"r{count}"
            self.tree.insert("", "end", iid=iid, values=(
                item.name if item.name else item.editor_id, item.plugin,
                item.form_id, ptext, state, item.source + (f": {item.mod_name}" if item.mod_name else "")
            ))
            self.visible_iids.add(iid)
            self._iid_to_item[iid] = item
            count += 1
        self.assignment_count.configure(text=(
            f"{len(self.assignments)} profile assignments · {len(self.removal_targets)} removals queued"
        ))

    def _select_visible(self) -> None:
        children = self.tree.get_children()
        if children:
            self.tree.selection_set(children)

    def _clear_selection(self) -> None:
        self.tree.selection_remove(self.tree.selection())

    def _refresh_profiles_list(self) -> None:
        if not hasattr(self, "profile_list"):
            return
        categories = sorted({p.category for p in self.profiles}, key=str.casefold)
        self.category_combo.configure(values=["All categories"] + categories)
        if self.profile_category_var.get() not in ["All categories"] + categories:
            self.profile_category_var.set("All categories")
        needle = self.profile_search_var.get().casefold().strip()
        category = self.profile_category_var.get()
        self._visible_profiles: list[Profile] = []
        self.profile_list.delete(0, tk.END)
        for profile in self.profiles:
            if category != "All categories" and profile.category != category:
                continue
            if needle and not any(needle in x.casefold() for x in (profile.name, profile.edid, profile.plugin, profile.description, profile.category)):
                continue
            self._visible_profiles.append(profile)
            prefix = "◆ " if profile.discovered else "  "
            self.profile_list.insert(tk.END, f"{prefix}{profile.name} — {profile.category}")
        self._show_profile_detail(None)

    def _on_profile_select(self, _event=None) -> None:
        sel = self.profile_list.curselection()
        if not sel:
            self._show_profile_detail(None)
            return
        profile = self._visible_profiles[sel[0]]
        self._show_profile_detail(profile)

    def _show_profile_detail(self, profile: Profile | None) -> None:
        self.profile_detail.configure(state="normal")
        self.profile_detail.delete("1.0", tk.END)
        if profile:
            self.selected_profile_var.set(profile.display)
            self.profile_detail.insert(tk.END, f"{profile.description}\n\nKeyword: {profile.edid}\nForm: {profile.reference}\nCategory: {profile.category}")
        else:
            self.selected_profile_var.set("No profile selected")
            self.profile_detail.insert(tk.END, "Choose a profile above. Search works across profile names, keywords, plugins, and descriptions.")
        self.profile_detail.configure(state="disabled")

    def _selected_profile(self) -> Profile | None:
        sel = self.profile_list.curselection()
        if not sel:
            return None
        return self._visible_profiles[sel[0]]

    def _selected_items(self) -> list[ArmorItem]:
        return [self._iid_to_item[iid] for iid in self.tree.selection() if iid in self._iid_to_item]

    def _assign_selected(self) -> None:
        profile = self._selected_profile()
        if not profile:
            messagebox.showinfo(APP_NAME, "Choose a VoiceFX profile in the right-hand picker first.")
            return
        items = self._selected_items()
        if not items:
            messagebox.showinfo(APP_NAME, "Select one or more armor records first.")
            return
        for item in items:
            self.removal_targets.pop(item.key, None)
            self.assignments[item.key] = (item, profile)
        self._refresh_table()
        self.status_var.set(f"Assigned {profile.name} to {len(items)} selected armor record(s).")

    def _auto_assign(self) -> None:
        assigned = 0
        for item in self.armor_items:
            if item.suggestion:
                profile = next((p for p in self.profiles if p.key == item.suggestion), None)
                if profile:
                    self.removal_targets.pop(item.key, None)
                    self.assignments[item.key] = (item, profile)
                    assigned += 1
        self._refresh_table()
        self.status_var.set(f"Applied {assigned} automatic suggestions. Review them before exporting.")
        if not assigned:
            messagebox.showinfo(APP_NAME, "No confident profile suggestions were found. Use the profile picker to assign records manually.")

    def _queue_voicefx_removal(self, items: list[ArmorItem], profiles: list[Profile]) -> None:
        if not items or not profiles:
            return
        for item in items:
            self.assignments.pop(item.key, None)
            self.removal_targets[item.key] = (item, list(profiles))
        self._refresh_table()
        profile_label = "all known VoiceFX profiles" if len(profiles) >= len(self.profiles) else ", ".join(p.name for p in profiles)
        self.status_var.set(f"Queued removal of {profile_label} from {len(items)} armor record(s).")

    def _remove_selected_profile(self) -> None:
        items = self._selected_items()
        profile = self._selected_profile()
        if not items:
            messagebox.showinfo(APP_NAME, "Select one or more armor records first.")
            return
        if not profile:
            messagebox.showinfo(APP_NAME, "Choose the VoiceFX profile to remove in the profile picker first.")
            return
        self._queue_voicefx_removal(items, [profile])

    def _remove_voicefx_selected(self) -> None:
        items = self._selected_items()
        if not items:
            messagebox.showinfo(APP_NAME, "Select one or more armor records first.")
            return
        if not self.profiles:
            messagebox.showwarning(APP_NAME, "No VoiceFX profiles are known yet. Scan the framework/profile plugins first.")
            return
        self._queue_voicefx_removal(items, self.profiles)

    def _clear_assignments(self) -> None:
        selected = self._selected_items()
        if selected:
            for item in selected:
                self.assignments.pop(item.key, None)
                self.removal_targets.pop(item.key, None)
        else:
            if (self.assignments or self.removal_targets) and not messagebox.askyesno(
                APP_NAME, "Clear every assignment and removal action?"
            ):
                return
            self.assignments.clear()
            self.removal_targets.clear()
        self._refresh_table()

    def _on_record_select(self, _event=None) -> None:
        items = self._selected_items()
        if len(items) == 1:
            item = items[0]
            assigned = self.assignments.get(item.key)
            if assigned:
                profile = assigned[1]
                self.status_var.set(f"Selected {item.plugin}|{item.form_id} → {profile.name}")
            elif item.suggestion:
                profile = next((p for p in self.profiles if p.key == item.suggestion), None)
                self.status_var.set(f"Suggested for {item.name}: {profile.name if profile else 'profile'}; assign manually or use Auto-assign.")
            else:
                self.status_var.set(f"Selected {item.plugin}|{item.form_id}. No automatic profile suggestion.")
        elif items:
            self.status_var.set(f"{len(items)} armor records selected.")

    def _on_record_double_click(self, event) -> None:
        iid = self.tree.identify_row(event.y)
        if iid and iid in self._iid_to_item:
            item = self._iid_to_item[iid]
            profile_key = item.suggestion
            if profile_key:
                matches = [(i, p) for i, p in enumerate(self._visible_profiles) if p.key == profile_key]
                if matches:
                    self.profile_list.selection_clear(0, tk.END)
                    self.profile_list.selection_set(matches[0][0])
                    self.profile_list.see(matches[0][0])
                    self._on_profile_select()

    def _add_custom_profile(self) -> None:
        name = simpledialog.askstring("Add custom profile", "Display name:", parent=self)
        if not name:
            return
        plugin = simpledialog.askstring("Add custom profile", "Keyword plugin filename (e.g. MyVoiceFX.esp):", parent=self)
        if not plugin:
            return
        form_id = simpledialog.askstring("Add custom profile", "Keyword FormID (six-digit local ID, e.g. 00100B):", parent=self)
        if not form_id:
            return
        form_id = form_id.strip().upper().replace("0X", "")
        if not re.fullmatch(r"[0-9A-F]{1,6}", form_id):
            messagebox.showerror(APP_NAME, "FormID must be 1 to 6 hexadecimal digits.")
            return
        category = simpledialog.askstring("Add custom profile", "Category (e.g. Custom VoiceFX):", initialvalue="Custom VoiceFX", parent=self) or "Custom VoiceFX"
        edid = simpledialog.askstring("Add custom profile", "EditorID (optional):", initialvalue="CustomKeyword", parent=self) or "CustomKeyword"
        profile = Profile(name.strip(), edid.strip(), plugin.strip(), form_id.zfill(6), category.strip(), "User-added keyword profile.", True)
        self.profiles = [p for p in self.profiles if p.key != profile.key] + [profile]
        self.profiles.sort(key=lambda p: (p.category.casefold(), p.name.casefold()))
        self._refresh_profiles_list()
        self.status_var.set(f"Added custom profile: {profile.display}")

    def _validate_assignments(self) -> bool:
        if not self.assignments and not self.removal_targets:
            messagebox.showwarning(APP_NAME, "No profile assignments or removal actions are queued.")
            return False
        target_items = [a for a, _ in self.assignments.values()] + [a for a, _profiles in self.removal_targets.values()]
        inactive = sorted({a.plugin for a in target_items if a.active is False}, key=str.casefold)
        if inactive:
            preview = ", ".join(inactive[:10])
            if len(inactive) > 10:
                preview += f" and {len(inactive)-10} more"
            if not messagebox.askyesno("Inactive plugin references", f"These target plugins are not enabled in the selected MO2 profile: {preview}\n\nRobCo will not find their records until those plugins are enabled. Export anyway?"):
                return False
        keyword_status = {p.filename.casefold(): p.active for p in self.plugin_infos}
        keyword_problems = set()
        for _armor, profile in self.assignments.values():
            key = profile.plugin.casefold()
            if key == "fallout4.esm":
                continue  # Base game master is assumed present.
            if key not in keyword_status:
                keyword_problems.add(f"{profile.plugin} (not found in scanned folders)")
            elif keyword_status[key] is False:
                keyword_problems.add(f"{profile.plugin} (inactive in selected MO2 profile)")
        if keyword_problems:
            ordered = sorted(keyword_problems, key=str.casefold)
            preview = ", ".join(ordered[:8])
            if len(ordered) > 8:
                preview += f" and {len(ordered)-8} more"
            if not messagebox.askyesno("Keyword plugin not verified",
                f"The selected profile keyword plugin(s) could not be verified as active: {preview}\n\nRobCo cannot add a keyword that is not loaded. Verify these plugin references before using the patch. Export anyway?"):
                return False
        return True

    def _refresh_audit(self) -> list[AuditFinding]:
        self.audit_findings = find_existing_assignments(
            self.assignments, self.plugin_infos, self.profiles, self.existing_robco_rules
        )
        return self.audit_findings

    def _show_audit(self) -> None:
        if not self.assignments:
            messagebox.showinfo(APP_NAME, "Assign VoiceFX profiles first, then run the audit.")
            return
        findings = self._refresh_audit()
        self._open_audit_dialog(findings, export_mode=False)

    def _open_audit_dialog(self, findings: list[AuditFinding], export_mode: bool):
        win = tk.Toplevel(self)
        win.title("VoiceFX conflict audit")
        win.geometry("980x480")
        win.transient(self)
        win.grab_set()
        exact_count = sum(1 for f in findings if f.kind == "exact")
        broad_count = sum(1 for f in findings if f.kind == "broad")
        ttk.Label(win, text=(
            f"{exact_count} exact existing assignment(s) · {broad_count} potential broad-rule overlap(s)"
        ), font=("TkDefaultFont", 11, "bold")).pack(anchor="w", padx=12, pady=(12, 4))
        ttk.Label(win, text=(
            "Exact matches come from loaded ESP/ESL/ESM armor keywords or explicit filterByArmors RobCo rules. "
            "Broad rules add a VoiceFX keyword but do not name a specific armor FormID, so their affected targets cannot be proven here."
        ), wraplength=940).pack(anchor="w", padx=12, pady=(0, 8))

        frame = ttk.Frame(win)
        frame.pack(fill="both", expand=True, padx=12, pady=5)
        columns = ("status", "armor", "proposed", "existing", "source")
        tree = ttk.Treeview(frame, columns=columns, show="headings", height=12)
        headings = [("status", "Finding", 135), ("armor", "Armor target", 250),
                    ("proposed", "Your profile", 145), ("existing", "Existing profile", 145),
                    ("source", "Existing source", 290)]
        for col, title, width in headings:
            tree.heading(col, text=title)
            tree.column(col, width=width, minwidth=80, stretch=(col in ("armor", "source")))
        y = ttk.Scrollbar(frame, orient="vertical", command=tree.yview)
        x = ttk.Scrollbar(frame, orient="horizontal", command=tree.xview)
        tree.configure(yscrollcommand=y.set, xscrollcommand=x.set)
        tree.grid(row=0, column=0, sticky="nsew")
        y.grid(row=0, column=1, sticky="ns")
        x.grid(row=1, column=0, sticky="ew")
        frame.rowconfigure(0, weight=1)
        frame.columnconfigure(0, weight=1)
        for finding in findings:
            if finding.kind == "broad":
                status = "Potential overlap"
            elif finding.same_profile:
                status = "Already assigned"
            else:
                status = "Different profile"
            tree.insert("", "end", values=(status, finding.armor_name,
                finding.proposed_profile.name,
                finding.existing_profile.name if finding.existing_profile else "Unknown",
                finding.source_label))
        if not findings:
            tree.insert("", "end", values=("Clear", "No existing assignment found", "", "", ""))

        result = {"choice": None}
        controls = ttk.Frame(win)
        controls.pack(fill="x", padx=12, pady=(5, 12))
        if export_mode:
            ttk.Label(controls, text="Choose how to handle flagged armor records:").pack(anchor="w", pady=(0, 5))
            buttons = ttk.Frame(controls)
            buttons.pack(fill="x")
            def choose(value):
                result["choice"] = value
                win.destroy()
            ttk.Button(buttons, text="Export non-conflicting only", command=lambda: choose("safe")).pack(side="left", padx=(0, 6))
            ttk.Button(buttons, text="Replace exact assignments", command=lambda: choose("replace")).pack(side="left", padx=6)
            ttk.Button(buttons, text="Export all anyway", command=lambda: choose("all")).pack(side="left", padx=6)
            ttk.Button(buttons, text="Cancel", command=win.destroy).pack(side="right")
            ttk.Label(controls, text=(
                "Safe: skips every flagged target. Replace: removes known existing VoiceFX keywords and adds yours, "
                "but skips broad-rule overlaps. All: keeps both assignments; runtime order may decide which profile wins."
            ), wraplength=940).pack(anchor="w", pady=(7, 0))
        else:
            ttk.Button(controls, text="Close", command=win.destroy).pack(side="right")
        self.wait_window(win)
        return result["choice"]

    def _prepare_export(self):
        if not self._validate_assignments():
            return None
        filtered = self.assignments.copy()
        removals: dict[str, list[Profile]] = {}
        removal_targets = self.removal_targets.copy()

        findings = self._refresh_audit() if self.assignments else []
        if findings:
            choice = self._open_audit_dialog(findings, export_mode=True)
            if choice is None:
                return None
            flagged = {f.armor_key for f in findings}
            broad_keys = {f.armor_key for f in findings if f.kind == "broad"}
            exact_by_key: dict[str, list[Profile]] = {}
            for finding in findings:
                if finding.kind == "exact" and finding.existing_profile:
                    exact_by_key.setdefault(finding.armor_key, []).append(finding.existing_profile)
            if choice == "safe":
                filtered = {key: value for key, value in filtered.items() if key not in flagged}
            elif choice == "replace":
                filtered = {key: value for key, value in filtered.items() if key not in broad_keys}
                removals = {key: profiles for key, profiles in exact_by_key.items() if key in filtered}
            if choice == "all" and not messagebox.askyesno(APP_NAME,
                "This export retains existing assignments alongside your new keywords. If profiles differ, VoiceFX runtime precedence may be ambiguous. Export anyway?"):
                return None
            if choice == "replace" and any("RobCo INI:" in f.source_label for f in findings if f.kind == "exact"):
                if not messagebox.askyesno(APP_NAME,
                    "Some existing assignments come from other RobCo INIs. This patch will add keywordsToRemove for the known old profiles, but another INI that runs later could add them again. Disable the old patch for a guaranteed single profile. Continue?"):
                    return None

        # A remove-only action removes every known VoiceFX keyword. Another existing
        # RobCo INI may add one back depending on RobCo's INI processing order.
        removal_risks = find_removal_readd_risks(removal_targets, self.existing_robco_rules, self.profiles)
        if removal_risks:
            preview = "\n".join(
                f"• {armor.name}: {rule.label} ({detail})"
                for armor, rule, detail in removal_risks[:12]
            )
            if len(removal_risks) > 12:
                preview += f"\n…and {len(removal_risks) - 12} more."
            if not messagebox.askyesno(
                "Existing RobCo rules may re-add VoiceFX",
                "The following active RobCo configurations also add VoiceFX profiles to selected armor. "
                "Your removal rule will remove known profiles, but a separately processed INI may add them again. "
                "For a guaranteed result, disable or edit the listed source patches.\n\n" + preview +
                "\n\nExport the removal rules anyway?"
            ):
                return None

        if not filtered and not removal_targets:
            messagebox.showwarning(APP_NAME, "Conflict handling left no actions to export. No file was created.")
            return None
        return filtered, removals, removal_targets

    def _export_ini(self) -> None:
        plan = self._prepare_export()
        if not plan:
            return
        assignments, removals, removal_targets = plan
        path = filedialog.asksaveasfilename(
            title="Save RobCo Patcher INI", defaultextension=".ini",
            initialfile="VoiceFX_Patcher_Studio.ini",
            filetypes=[("INI configuration", "*.ini"), ("All files", "*.*")],
        )
        if not path:
            return
        self._write_ini(Path(path), assignments, removals, removal_targets)

    def _write_ini(self, path: Path, assignments, removals=None, removal_targets=None) -> None:
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(build_ini(assignments, removals, removal_targets, self.profiles), encoding="utf-8")
            self.status_var.set(f"Saved {len(assignments)} assignments and {len(removal_targets or {})} removals to {path}")
            messagebox.showinfo(APP_NAME, f"RobCo INI saved:\n{path}\nAssignments: {len(assignments)}\nRemovals: {len(removal_targets or {})}")
        except OSError as exc:
            messagebox.showerror(APP_NAME, f"Could not write INI:\n{exc}")

    def _export_mo2_mod(self) -> None:
        plan = self._prepare_export()
        if not plan:
            return
        assignments, removals, removal_targets = plan
        instance_text = self.mo2_instance_var.get().strip()
        instance = Path(instance_text) if instance_text else None
        if instance and instance.name.casefold() == "mods" and instance.is_dir():
            mods_root = instance
        else:
            mods_root = (instance / "mods") if instance and (instance / "mods").is_dir() else None
        if not mods_root:
            mods_root = Path(filedialog.askdirectory(title="Select the MO2 mods folder where the generated patch mod should be created"))
        if not mods_root or not mods_root.is_dir():
            return
        mod_name = simpledialog.askstring("Create MO2 mod", "New mod folder name:", initialvalue="VoiceFX Patcher Studio - Generated", parent=self)
        if not mod_name:
            return
        safe_name = mod_name.strip().replace("/", "_").replace("\\", "_")
        target = mods_root / safe_name
        if target.exists() and not messagebox.askyesno(APP_NAME, f"{target} already exists. Replace its F4SE/Plugins/RobCo_Patcher/armor INI? Other files will be left untouched."):
            return
        try:
            ini_dir = target / ROBCO_ARMOR_RELATIVE
            ini_dir.mkdir(parents=True, exist_ok=True)
            (ini_dir / "VoiceFX_Patcher_Studio.ini").write_text(
                build_ini(assignments, removals, removal_targets, self.profiles), encoding="utf-8"
            )
            readme = (
                "VoiceFX Patcher Studio - Generated MO2 mod\n\n"
                "Enable this mod in the MO2 left pane. It contains a RobCo Patcher INI only; no ESP/ESL is created.\n"
                "Requirements: VoiceFX Framework and RobCo Patcher.\n"
                "The INI is located at F4SE/Plugins/RobCo_Patcher/armor/VoiceFX_Patcher_Studio.ini.\n"
                "Review the INI if you change or remove any referenced armor or keyword plugin.\n"
            )
            (target / "README.txt").write_text(readme, encoding="utf-8")
            self.status_var.set(
                f"Created MO2 mod: {target} ({len(assignments)} assignments, {len(removal_targets)} removals)"
            )
            if messagebox.askyesno(APP_NAME, f"Created MO2 patch mod:\n{target}\n\nOpen this folder?"):
                try:
                    os.startfile(target)  # type: ignore[attr-defined]
                except AttributeError:
                    import subprocess
                    subprocess.Popen(["xdg-open", str(target)])
        except OSError as exc:
            messagebox.showerror(APP_NAME, f"Could not create MO2 patch mod:\n{exc}")

    def _show_help(self) -> None:
        messagebox.showinfo(APP_NAME,
            "Workflow\n\n"
            "1. Select your MO2 instance folder (the folder containing mods/ and profiles/) or its mods/ folder.\n"
            "2. Select an MO2 profile. Optionally choose the Fallout 4 game root or Data folder too.\n"
            "3. Scan plugins. The app reads plugin-owned ARMO records from ESP/ESL/ESM files.\n"
            "4. Search the armor list. Uncheck 'Helmet-like only' to browse every armor record.\n"
            "5. Choose a VoiceFX profile on the right and assign it to selected armor, remove that selected profile, or remove all known VoiceFX profiles.\n"
            "6. Review suggestions and create an MO2-ready patch mod. The pre-export audit checks existing RobCo INIs and plugin armor keywords for duplicate or conflicting VoiceFX assignments.\n\n"
            "Remove selected profile queues keywordsToRemove for only the selected profile. Remove all VoiceFX queues removal for every known built-in and discovered VoiceFX profile, including Power Armor helmet profiles. These are RobCo INI operations; they do not edit source ESP/ESL files.\n\n"
            "The profile list contains the published VoiceFX profiles and detects additional VoiceFX_* and ma_*_Helmet keywords in scanned plugins. You can also add a custom keyword profile manually.\n\n"
            "MO2 support: the scanner reads the selected profile's plugins.txt and modlist.txt. Duplicate plugin filenames are resolved using MO2's effective virtual Data layer: Overwrite first, then the highest-priority enabled left-pane mod, then the physical Fallout 4 Data file. Lower-priority copies are treated as overwritten files, not duplicate-plugin errors. If modlist.txt is missing, the app warns that the winner cannot be verified.\n\n"
            "Only plugin-owned records are listed. An override record keeps the FormID of the original owning plugin; patch that original plugin/FormID instead."
        )


if __name__ == "__main__":
    app = VoiceFXStudio()
    app.mainloop()
