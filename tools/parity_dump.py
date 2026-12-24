#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Generate expected INI outputs from the Python implementation for the
byte-parity harness (crates/voicefx-core/tests/parity.rs).

The app version is read from the workspace Cargo.toml so both sides emit
identical header lines. Scenarios here and in tests/parity.rs must stay
identical; each side fails loudly if the other grows or shrinks.
"""
import argparse
import filecmp
import importlib.util
import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORKSPACE = ROOT / "Cargo.toml"
PYTHON_APP = ROOT / "python" / "voicefx_patcher_studio.py"
EXPECTED_DIR = ROOT / "crates" / "voicefx-core" / "tests" / "parity" / "expected"


def app_version() -> str:
    match = re.search(r'version = "([^"]+)"', WORKSPACE.read_text(encoding="utf-8"))
    if not match:
        raise SystemExit("could not read workspace version from Cargo.toml")
    return match.group(1)


def load_module():
    spec = importlib.util.spec_from_file_location(
        "voicefx_patcher_studio", PYTHON_APP
    )
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)
    mod.APP_VERSION = app_version()
    return mod


def corpus(mod):
    """Scenarios shared with tests/parity.rs — keep both sides identical."""
    def armor(plugin="NCRArmourPack.esl", form_id="00080B", name="NCR Helmet",
              edid="armo_NCRHelmet", mod_name="NCR Outfit Pack"):
        record = mod.PluginRecord("ARMO", 0x0100080B, form_id, edid, name)
        return mod.ArmorItem(plugin, form_id, name, edid, "MO2", mod_name, True, None, record)

    all_profiles = mod.load_profiles([])
    metal = next(p for p in all_profiles if p.edid == "VoiceFX_Helmet_Metal")
    helmet = next(p for p in all_profiles if p.edid == "VoiceFX_Helmet")
    respirator = next(p for p in all_profiles if p.edid == "VoiceFX_Respirator")
    a = armor()

    b_two = armor(plugin="B.esp", form_id="000002", name="B Two", edid="armo_BTwo", mod_name="")
    b_one = armor(plugin="B.esp", form_id="000001", name="B One", edid="armo_BOne", mod_name="")
    a_three = armor(plugin="a.esp", form_id="000003", name="A Three", edid="armo_AThree", mod_name="")
    crlf = armor(name="Bad\r\nName", edid="armo_Bad")

    return {
        "01_empty": ({}, {}, {}, None),
        "02_single_assignment": ({a.key: (a, metal)}, {}, {}, None),
        "03_replace_mode": ({a.key: (a, helmet)}, {a.key: [metal, respirator, helmet]}, {}, None),
        "04_remove_only_single": ({}, {}, {a.key: (a, [metal])}, None),
        "05_remove_only_all": ({}, {}, {a.key: (a, all_profiles)}, None),
        "06_group_sort_order": (
            {b_two.key: (b_two, metal), b_one.key: (b_one, helmet), a_three.key: (a_three, respirator)},
            {}, {}, None,
        ),
        "07_crlf_name": ({crlf.key: (crlf, metal)}, {}, {}, None),
        "08_empty_all_profiles_falls_back": ({a.key: (a, metal)}, {}, {}, []),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true",
                        help="regenerate into a temp dir and diff against the committed expected files")
    args = parser.parse_args()
    mod = load_module()
    scenarios = corpus(mod)

    if args.check:
        out = Path(tempfile.mkdtemp())
    else:
        out = EXPECTED_DIR
        out.mkdir(parents=True, exist_ok=True)
    for name, (assignments, removals, removal_targets, all_profiles) in scenarios.items():
        text = mod.build_ini(assignments, removals, removal_targets, all_profiles)
        (out / f"{name}.ini").write_text(text, encoding="utf-8", newline="\n")

    if args.check:
        failures = [
            path.name
            for path in sorted(EXPECTED_DIR.glob("*.ini"))
            if not filecmp.cmp(path, out / path.name, shallow=False)
        ]
        for name in failures:
            print(f"PARITY MISMATCH: {name}")
        if failures:
            sys.exit(1)
        print(f"parity ok: {len(scenarios)} scenarios byte-identical")


if __name__ == "__main__":
    main()
