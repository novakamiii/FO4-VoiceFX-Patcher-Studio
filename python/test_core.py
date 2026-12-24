# SPDX-License-Identifier: GPL-3.0-only
import importlib.util
import struct
import tempfile
import unittest
from pathlib import Path

APP = Path(__file__).with_name("voicefx_patcher_studio.py")
spec = importlib.util.spec_from_file_location("voicefx_patcher_studio", APP)
mod = importlib.util.module_from_spec(spec)
import sys
sys.modules[spec.name] = mod
spec.loader.exec_module(mod)


def subrecord(sig: str, payload: bytes) -> bytes:
    return sig.encode("ascii") + struct.pack("<H", len(payload)) + payload


def record(sig: str, form_id: int, payload: bytes, flags: int = 0) -> bytes:
    return sig.encode("ascii") + struct.pack("<IIIIHH", len(payload), flags, form_id, 0, 44, 0) + payload


def make_plugin(path: Path, flags: int, masters: list[str], records: list[bytes]) -> None:
    header_payload = b"".join(subrecord("MAST", name.encode() + b"\x00") for name in masters)
    tes4 = record("TES4", 0, header_payload, flags)
    grouped = b"".join(records)
    group = (b"GRUP" + struct.pack("<I", 24 + len(grouped)) + b"ARMO" +
             struct.pack("<I", 0) + struct.pack("<I", 0) + struct.pack("<HH", 0, 0) + grouped)
    path.write_bytes(tes4 + group)


class PluginTests(unittest.TestCase):
    def test_esl_owned_form_and_override_filter(self):
        with tempfile.TemporaryDirectory() as td:
            path = Path(td) / "Example.esl"
            own = record("ARMO", 0x0100080B,
                         subrecord("EDID", b"armo_TestHelmet\x00") +
                         subrecord("FULL", b"Test Helmet\x00"))
            overridden = record("ARMO", 0x000008F6,
                                subrecord("EDID", b"armo_OverrideHelmet\x00"))
            make_plugin(path, mod.ESL_HEADER_FLAG, ["Fallout4.esm"], [own, overridden])
            parsed = mod.parse_plugin(path)
            self.assertEqual([r.local_form_id for r in parsed.records], ["00080B"])
            self.assertEqual(parsed.records[0].display_name, "Test Helmet")

    def test_auto_suggestions_do_not_tag_non_headwear_or_patriot_ring(self):
        profiles = mod.load_profiles([])
        cases = [
            ("f3DNPC_Armor_PatriotRing", "Championship Ring", None),
            ("Armor_Riot_Torso", "Riot Armor Chestplate", None),
            ("armo_RangerCombatArmor_GT", "Ranger Combat Armor Enhanced GT", None),
            ("armo_RiotGearArmor_GT", "Riot Gear Enhanced GT", None),
            ("00_Armor_Power_APA_Torso", "APA Mk. 1 Torso", None),
        ]
        for edid, name, expected in cases:
            with self.subTest(name=name):
                record = mod.PluginRecord("ARMO", 0x01000001, "000001", edid, name)
                self.assertEqual(mod.suggest_profile(record, "Example.esp", profiles), expected)

    def test_auto_suggestions_keep_riot_helmet_as_metal_helmet(self):
        profiles = mod.load_profiles([])
        record = mod.PluginRecord(
            "ARMO", 0x010008F6, "0008F6", "armo_RiotHelmet_GT", "Riot Gear Helmet GT"
        )
        suggestion = mod.suggest_profile(record, "NCROutfitGT_EN.esp", profiles)
        self.assertEqual(
            next(p for p in profiles if p.key == suggestion).edid,
            "VoiceFX_Helmet_Metal",
        )

    def test_voicefx_profile_and_robco_output(self):
        with tempfile.TemporaryDirectory() as td:
            path = Path(td) / "RangerEnhanced.esp"
            own = record("ARMO", 0x0100080B,
                         subrecord("EDID", b"armo_RangerCombatHelmet_GT\x00") +
                         subrecord("FULL", b"Ranger Combat Helmet GT\x00"))
            make_plugin(path, mod.ESL_HEADER_FLAG, ["NCRArmourPack.esl"], [own])
            parsed = mod.parse_plugin(path)
            profiles = mod.load_profiles([parsed])
            armor_record = parsed.records[0]
            suggestion = mod.suggest_profile(armor_record, parsed.filename, profiles)
            selected = next(p for p in profiles if p.key == suggestion)
            armor = mod.ArmorItem(parsed.filename, armor_record.local_form_id,
                                  armor_record.label, armor_record.editor_id,
                                  "MO2", "Ranger Armor Enhanced", True, suggestion, armor_record)
            ini = mod.build_ini({armor.key: (armor, selected)})
            self.assertIn(
                "filterByArmors=RangerEnhanced.esp|00080B:keywordsToAdd=VoiceFXFramework.esp|00100B",
                ini,
            )

    def test_full_plugin_owned_form_detection(self):
        with tempfile.TemporaryDirectory() as td:
            path = Path(td) / "NormalMod.esp"
            own = record("ARMO", 0x01012345, subrecord("EDID", b"armo_Test\x00"))
            override = record("ARMO", 0x00012345, subrecord("EDID", b"armo_Override\x00"))
            make_plugin(path, 0, ["Fallout4.esm"], [own, override])
            parsed = mod.parse_plugin(path)
            self.assertEqual([r.local_form_id for r in parsed.records], ["012345"])

    def test_profile_discovery_and_armor_suggestions(self):
        with tempfile.TemporaryDirectory() as td:
            path = Path(td) / "VoiceFXFramework.esp"
            kw = record("KYWD", 0x01001020, subrecord("EDID", b"VoiceFX_Cyber_Respirator\x00"))
            make_plugin(path, 0, ["Fallout4.esm"], [kw])
            parsed = mod.parse_plugin(path)
            profiles = mod.load_profiles([parsed])
            discovered = next(p for p in profiles if p.edid == "VoiceFX_Cyber_Respirator")
            self.assertEqual(discovered.form_id, "001020")

            armor_path = Path(td) / "Remnants.esp"
            pa = record("ARMO", 0x0100080A,
                        subrecord("EDID", b"armo_APA_Mk1_Helm\x00") +
                        subrecord("FULL", b"APA Mk. 1 Helm\x00"))
            make_plugin(armor_path, mod.ESL_HEADER_FLAG, ["Fallout4.esm"], [pa])
            armor = mod.parse_plugin(armor_path).records[0]
            suggestion = mod.suggest_profile(armor, armor_path.name, profiles)
            self.assertEqual(next(p for p in profiles if p.key == suggestion).edid, "ma_X01_Helmet")


    def test_existing_voicefx_keyword_in_plugin_armor_record(self):
        with tempfile.TemporaryDirectory() as td:
            path = Path(td) / "Patch.esp"
            armor = record(
                "ARMO", 0x01000010,
                subrecord("EDID", b"armo_TestHelmet\x00") +
                subrecord("FULL", b"Test Helmet\x00") +
                subrecord("KWDA", struct.pack("<I", 0x0000100B)),
            )
            make_plugin(path, 0, ["VoiceFXFramework.esp"], [armor])
            parsed = mod.parse_plugin(path)
            parsed.active = True
            for ref in parsed.armor_keyword_refs:
                ref.active = True
            self.assertEqual(len(parsed.armor_keyword_refs), 1)
            found = parsed.armor_keyword_refs[0]
            self.assertEqual(found.armor_plugin, "Patch.esp")
            self.assertEqual(found.armor_form_id, "000010")
            self.assertEqual(found.keyword_ref, "VoiceFXFramework.esp|00100B")

    def test_robco_ini_discovery_requires_plugins_subdirectory(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            actual = root / "F4SE" / "Plugins" / "RobCo_Patcher" / "armor" / "voicefx.ini"
            legacy_wrong = root / "F4SE" / "RobCo_Patcher" / "armor" / "voicefx.ini"
            actual.parent.mkdir(parents=True)
            legacy_wrong.parent.mkdir(parents=True)
            self.assertTrue(mod._is_robco_armor_ini(actual))
            self.assertFalse(mod._is_robco_armor_ini(legacy_wrong))

    def test_generated_ini_documents_correct_robco_path(self):
        ini = mod.build_ini({})
        self.assertIn("Data/F4SE/Plugins/RobCo_Patcher/armor/", ini)
        self.assertNotIn("Data/F4SE/RobCo_Patcher/armor/", ini)

    def test_existing_robco_ini_exact_and_broad_rules(self):
        with tempfile.TemporaryDirectory() as td:
            ini = Path(td) / "F4SE" / "Plugins" / "RobCo_Patcher" / "armor" / "existing.ini"
            ini.parent.mkdir(parents=True)
            ini.write_text(
                "filterByArmors=NCRArmourPack.esl|00080B:keywordsToAdd=VoiceFXFramework.esp|00100B\n"
                "filterByModNames=Some Mod:keywordsToAdd=VoiceFXFramework.esp|001007\n",
                encoding="utf-8",
            )
            rules = mod.parse_robco_armor_ini(ini, "MO2", "Existing Patch", True)
            self.assertEqual(len(rules), 2)
            self.assertEqual(rules[0].armor_refs, ["NCRArmourPack.esl|00080B"])
            self.assertFalse(rules[0].broad)
            self.assertTrue(rules[1].broad)

    def test_audit_finds_exact_existing_assignment(self):
        with tempfile.TemporaryDirectory() as td:
            path = Path(td) / "Patch.esp"
            armor = record(
                "ARMO", 0x01000010,
                subrecord("EDID", b"armo_TestHelmet\x00") +
                subrecord("FULL", b"Test Helmet\x00") +
                subrecord("KWDA", struct.pack("<I", 0x0000100B)),
            )
            make_plugin(path, 0, ["VoiceFXFramework.esp"], [armor])
            parsed = mod.parse_plugin(path)
            parsed.active = True
            for ref in parsed.armor_keyword_refs:
                ref.active = True
            profiles = mod.load_profiles([parsed])
            armor_record = next(r for r in parsed.records if r.signature == "ARMO")
            item = mod.ArmorItem("Patch.esp", armor_record.local_form_id, armor_record.label,
                                 armor_record.editor_id, "MO2", "Patch Mod", True, None, armor_record)
            metal = next(p for p in profiles if p.edid == "VoiceFX_Helmet_Metal")
            findings = mod.find_existing_assignments({item.key: (item, metal)}, [parsed], profiles, [])
            self.assertEqual(len(findings), 1)
            self.assertEqual(findings[0].kind, "exact")
            self.assertEqual(findings[0].existing_profile.edid, "VoiceFX_Helmet_Metal")

    def test_mo2_profile_active_status_and_mods_folder_selection(self):
        with tempfile.TemporaryDirectory() as td:
            instance = Path(td) / "Instance"
            mod_dir = instance / "mods" / "Test Armor Mod"
            profile_dir = instance / "profiles" / "Default"
            mod_dir.mkdir(parents=True)
            profile_dir.mkdir(parents=True)
            plugin = mod_dir / "TestArmor.esp"
            rec = record("ARMO", 0x01000123, subrecord("EDID", b"armo_TestHelmet\x00"))
            make_plugin(plugin, 0, ["Fallout4.esm"], [rec])
            (profile_dir / "plugins.txt").write_text("*TestArmor.esp\n")
            (profile_dir / "modlist.txt").write_text("+Test Armor Mod\n")
            infos, warnings = mod.collect_plugin_candidates(
                instance / "mods", profile_dir, None, None, True
            )
            self.assertEqual(len(infos), 1)
            self.assertEqual(infos[0].filename, "TestArmor.esp")
            self.assertTrue(infos[0].active)
            self.assertEqual(infos[0].mod_name, "Test Armor Mod")
            self.assertEqual(mod.resolve_mo2_paths(instance / "mods")[1], instance / "profiles")

    def test_remove_only_ini_removes_one_selected_voicefx_profile(self):
        armor_record = mod.PluginRecord("ARMO", 0x0100080B, "00080B", "armo_NCRHelmet", "NCR Helmet")
        armor = mod.ArmorItem("NCRArmourPack.esl", "00080B", "NCR Helmet", "armo_NCRHelmet",
                              "MO2", "NCR Outfit Pack", True, None, armor_record)
        profiles = [p for p in mod.load_profiles([]) if p.edid == "VoiceFX_Helmet_Metal"]
        ini = mod.build_ini({}, removal_targets={armor.key: (armor, profiles)}, all_profiles=profiles)
        expected = "filterByArmors=NCRArmourPack.esl|00080B:keywordsToRemove=VoiceFXFramework.esp|00100B"
        self.assertIn(expected, ini)
        self.assertNotIn(":keywordsToAdd=", ini)

    def test_remove_only_ini_removes_all_known_profiles(self):
        armor_record = mod.PluginRecord("ARMO", 0x0100080B, "00080B", "armo_NCRHelmet", "NCR Helmet")
        armor = mod.ArmorItem("NCRArmourPack.esl", "00080B", "NCR Helmet", "armo_NCRHelmet",
                              "MO2", "NCR Outfit Pack", True, None, armor_record)
        profiles = mod.load_profiles([])
        ini = mod.build_ini({}, removal_targets={armor.key: (armor, profiles)}, all_profiles=profiles)
        self.assertIn("keywordsToRemove=", ini)
        self.assertIn("VoiceFXFramework.esp|001001", ini)
        self.assertIn("Fallout4.esm|183194", ini)
        self.assertNotIn(":keywordsToAdd=", ini)

    def test_removal_audit_warns_if_another_robco_rule_may_readd_profile(self):
        with tempfile.TemporaryDirectory() as td:
            ini_path = Path(td) / "F4SE" / "Plugins" / "RobCo_Patcher" / "armor" / "existing.ini"
            ini_path.parent.mkdir(parents=True)
            ini_path.write_text(
                "filterByArmors=NCRArmourPack.esl|00080B:keywordsToAdd=VoiceFXFramework.esp|00100B\n"
            )
            rules = mod.parse_robco_armor_ini(ini_path, "MO2", "Existing Patch", True)
            armor_record = mod.PluginRecord("ARMO", 0x0100080B, "00080B", "armo_NCRHelmet", "NCR Helmet")
            armor = mod.ArmorItem("NCRArmourPack.esl", "00080B", "NCR Helmet", "armo_NCRHelmet",
                                  "MO2", "NCR Outfit Pack", True, None, armor_record)
            profiles = mod.load_profiles([])
            metal = next(p for p in profiles if p.edid == "VoiceFX_Helmet_Metal")
            risks = mod.find_removal_readd_risks({armor.key: (armor, [metal])}, rules, profiles)
            self.assertEqual(len(risks), 1)
            self.assertEqual(risks[0][1].mod_name, "Existing Patch")


class MO2PriorityTests(unittest.TestCase):
    def _write_plugin(self, path: Path, local_id: int, label: str) -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        armor = record(
            "ARMO", 0x01000000 | local_id,
            subrecord("EDID", f"armo_{label}Helmet\x00".encode()) +
            subrecord("FULL", f"{label} Helmet\x00".encode()),
        )
        make_plugin(path, 0, ["Fallout4.esm"], [armor])

    def test_enabled_mo2_left_pane_priority_wins_without_duplicate_warning(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td) / "Instance"
            (root / "mods" / "Mod A").mkdir(parents=True)
            (root / "mods" / "Mod B").mkdir(parents=True)
            profile = root / "profiles" / "Default"
            profile.mkdir(parents=True)
            self._write_plugin(root / "mods" / "Mod A" / "Shared.esp", 0x101, "Lower")
            self._write_plugin(root / "mods" / "Mod B" / "Shared.esp", 0x102, "Winner")
            (profile / "modlist.txt").write_text("+Mod A\n+Mod B\n", encoding="utf-8")
            (profile / "plugins.txt").write_text("*Shared.esp\n", encoding="utf-8")
            infos, warnings = mod.collect_plugin_candidates(root, profile, None, None, True)
            self.assertEqual(len(infos), 1)
            self.assertEqual(infos[0].mod_name, "Mod B")
            self.assertEqual(infos[0].records[0].display_name, "Winner Helmet")
            self.assertFalse(any("Duplicate plugin filename" in warning for warning in warnings))

    def test_disabled_mo2_copy_does_not_shadow_physical_data(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td) / "Instance"
            (root / "mods" / "Disabled Mod").mkdir(parents=True)
            profile = root / "profiles" / "Default"
            profile.mkdir(parents=True)
            game = Path(td) / "Fallout 4"
            (game / "Data").mkdir(parents=True)
            self._write_plugin(root / "mods" / "Disabled Mod" / "Shared.esp", 0x101, "Disabled")
            self._write_plugin(game / "Data" / "Shared.esp", 0x102, "VanillaData")
            (profile / "modlist.txt").write_text("-Disabled Mod\n", encoding="utf-8")
            (profile / "plugins.txt").write_text("*Shared.esp\n", encoding="utf-8")
            infos, _warnings = mod.collect_plugin_candidates(root, profile, game, None, True)
            self.assertEqual(len(infos), 1)
            self.assertEqual(infos[0].source, "Fallout 4 Data")
            self.assertEqual(infos[0].records[0].display_name, "VanillaData Helmet")

    def test_mo2_overwrite_wins_over_enabled_left_pane_mod(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td) / "Instance"
            (root / "mods" / "Armor Mod").mkdir(parents=True)
            profile = root / "profiles" / "Default"
            profile.mkdir(parents=True)
            overwrite = root / "overwrite"
            self._write_plugin(root / "mods" / "Armor Mod" / "Shared.esp", 0x101, "ModFile")
            self._write_plugin(overwrite / "Shared.esp", 0x102, "OverwriteFile")
            (profile / "modlist.txt").write_text("+Armor Mod\n", encoding="utf-8")
            (profile / "plugins.txt").write_text("*Shared.esp\n", encoding="utf-8")
            infos, _warnings = mod.collect_plugin_candidates(root, profile, None, None, True)
            self.assertEqual(len(infos), 1)
            self.assertEqual(infos[0].source, "MO2 Overwrite")
            self.assertEqual(infos[0].records[0].display_name, "OverwriteFile Helmet")

    def test_no_enabled_mo2_mod_uses_data_instead_of_arbitrary_mod_copy(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td) / "Instance"
            (root / "mods" / "Disabled A").mkdir(parents=True)
            (root / "mods" / "Disabled B").mkdir(parents=True)
            profile = root / "profiles" / "Default"
            profile.mkdir(parents=True)
            game = Path(td) / "Fallout 4"
            (game / "Data").mkdir(parents=True)
            self._write_plugin(root / "mods" / "Disabled A" / "Shared.esp", 0x101, "DisabledA")
            self._write_plugin(root / "mods" / "Disabled B" / "Shared.esp", 0x102, "DisabledB")
            self._write_plugin(game / "Data" / "Shared.esp", 0x103, "DataWinner")
            (profile / "modlist.txt").write_text("-Disabled A\n-Disabled B\n", encoding="utf-8")
            (profile / "plugins.txt").write_text("*Shared.esp\n", encoding="utf-8")
            infos, _warnings = mod.collect_plugin_candidates(root, profile, game, None, False)
            self.assertEqual(len(infos), 1)
            self.assertEqual(infos[0].source, "Fallout 4 Data")
            self.assertEqual(infos[0].records[0].display_name, "DataWinner Helmet")

    def test_duplicate_robco_ini_uses_left_pane_priority(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td) / "Instance"
            profile = root / "profiles" / "Default"
            profile.mkdir(parents=True)
            for mod_name, keyword in (("Low Priority", "VoiceFXFramework.esp|001007"),
                                      ("High Priority", "VoiceFXFramework.esp|00100B")):
                ini = root / "mods" / mod_name / "F4SE" / "Plugins" / "RobCo_Patcher" / "armor" / "shared.ini"
                ini.parent.mkdir(parents=True)
                ini.write_text(f"filterByArmors=Shared.esp|000101:keywordsToAdd={keyword}\n", encoding="utf-8")
            (profile / "modlist.txt").write_text("+Low Priority\n+High Priority\n", encoding="utf-8")
            rules, warnings = mod.collect_robco_armor_configs(root, profile, None, None)
            self.assertEqual(len(rules), 1)
            self.assertEqual(rules[0].mod_name, "High Priority")
            self.assertEqual(rules[0].profile_refs, ["VoiceFXFramework.esp|00100B"])
            self.assertEqual(warnings, [])


if __name__ == "__main__":
    unittest.main()
