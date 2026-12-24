# VoiceFX Patcher Studio 2.0.0

A native desktop utility for Fallout 4 that scans ESP/ESL/ESM plugins, assigns or removes VoiceFX Framework armor profiles, audits existing VoiceFX/RobCo assignments, and exports RobCo Patcher armor INI files.

**License:** GNU General Public License v3.0 only (`GPL-3.0-only`). See [`LICENSE`](LICENSE) for the complete terms.

Version 2.0.0 is a complete Rust rewrite of the 1.0.0 Python edition. The generated INI output is verified byte-identical to 1.0.0 by an automated parity test, and a 1.0.0 installation's settings file is picked up unchanged.

**Windows users:** download the standalone `VoiceFX_Patcher_Studio.exe` package from the [GitHub Releases](https://github.com/novakamiii/FO4-VoiceFX-Patcher-Studio/releases) page. No runtime installation is required.

**Linux users:** download the Linux ZIP from the same release and run the binary (see [Linux installation](#linux-installation)), or build from source with a Rust toolchain.

## What it does

- Scans Mod Organizer 2 (MO2) instances, Fallout 4 `Data`, and an additional plugin folder.
- Reads ESP, ESL, and ESM plugin records, including armor records and their keyword arrays.
- Resolves overwritten plugin copies using MO2's active profile and left-pane priority information.
- Discovers VoiceFX profile keywords and provides a searchable, category-filtered profile picker.
- Suggests profiles for headwear records; suggestions are conservative and can be changed manually.
- Assigns a selected VoiceFX profile to one or more armor records.
- Removes one selected profile or all recognized profiles from selected records.
- Audits existing plugin keyword assignments and RobCo armor INIs for exact and possible broad conflicts.
- Exports a standalone RobCo Patcher INI or creates an MO2-ready patch mod.
- Cancels a running scan.

The app only reads plugin files and writes its own INI/configuration output. It does not edit ESP/ESL/ESM files or redistribute assets from other mods. It does not contact the internet.

## Windows installation

1. Download `VoiceFX_Patcher_Studio_2.0.0_Windows_x64.zip` from the latest GitHub Release or the Nexus Mods file page.
2. Extract the ZIP to a normal folder (do not run the EXE from inside the ZIP).
3. Double-click `VoiceFX_Patcher_Studio.exe`.

The Windows EXE is a native Rust build with no bundled interpreter. On first launch, Windows may display a SmartScreen warning because the executable is not code-signed. Only run it if it came from the project's official release page and its checksum matches the published checksum, when provided.

## Linux installation

**From the release ZIP:**

1. Download `VoiceFX_Patcher_Studio_2.0.0_Linux_x64.zip` from the latest GitHub Release or the Nexus Mods file page.
2. Extract the ZIP to a normal folder.
3. Make the binary executable and run it:

```bash
chmod +x VoiceFX_Patcher_Studio
./VoiceFX_Patcher_Studio
```

(The ZIP packaging does not carry the executable bit, so `chmod +x` is required once after extraction.)

**From source:**

- A Rust toolchain (<https://rustup.rs>) and the standard build prerequisites for your distribution.

```bash
cargo run --release -p voicefx-gui
```

## Basic workflow

1. Select an MO2 instance folder (the folder containing `mods/` and `profiles/`) or select its `mods/` folder.
2. Select the MO2 profile to read its `plugins.txt` and `modlist.txt`.
3. Optionally select the Fallout 4 game root or its `Data` folder, and/or an additional plugin folder.
4. Click **Scan plugins**.
5. Search the armor records. The **Helmet-like only** checkbox filters the initial list; disable it to browse all armor records.
6. Select one or more armor records, then select a VoiceFX profile from the searchable picker.
7. Assign a profile, queue removal of the selected profile, or queue removal of all recognized VoiceFX profiles.
8. Run **Audit existing VoiceFX patches** and resolve any conflicts.
9. Use **Create MO2-ready patch mod** (recommended) or **Save RobCo INI as**.

## MO2 priority handling

When the same plugin filename appears in more than one location, the scanner tries to use the MO2 virtual Data winner rather than treating every physical copy as active:

1. MO2 `overwrite/` directory
2. Highest-priority enabled mod in the selected profile's `modlist.txt`
3. Physical Fallout 4 `Data/` copy
4. Additional folder as a fallback

Disabled MO2 mods do not shadow enabled mods. The app uses the selected profile's plugin activation list where available. If MO2 metadata is missing or incomplete, the app displays a warning because the exact winning file cannot be established reliably.

## Profile assignment and removal

- **Assign selected to profile** adds the selected keyword using RobCo Patcher's `keywordsToAdd` operation.
- **Remove selected profile** emits `keywordsToRemove` for only the currently selected profile.
- **Remove all VoiceFX** emits removals for the built-in and discovered profiles known to the current scan/session.
- Replacing an assignment can remove a previously detected profile before adding the new one.

The app cannot guarantee a removal if a different RobCo INI runs later and adds the same keyword back. Disable or edit that other patch if the audit reports it as a re-add risk.

## RobCo Patcher output location

For RobCo Patcher 6.x, armor configuration files belong under:

```text
Data/F4SE/Plugins/RobCo_Patcher/armor/
```

The **Create MO2-ready patch mod** option creates:

```text
<MO2 mods>/<generated mod>/
└── F4SE/
    └── Plugins/
        └── RobCo_Patcher/
            └── armor/
                └── VoiceFX_Patcher_Studio.ini
```

Enable the generated mod in MO2's left pane. No ESP/ESL plugin is created.

## Credits and dependencies

- [VoiceFX Framework](https://www.nexusmods.com/fallout4/mods/108637) by [cwmlolzlz](https://www.nexusmods.com/profile/cwmlolzlz) supplies the in-game audio profiles.
- [RobCo Patcher](https://www.nexusmods.com/fallout4/mods/69798) by [Zzyxzz](https://www.nexusmods.com/profile/Zzyxzz) applies the generated INI changes at runtime.
- MO2 support reads MO2 profile metadata; MO2 itself is optional.

This application is an independent utility. It is not affiliated with or endorsed by the authors of VoiceFX Framework, RobCo Patcher, Mod Organizer 2, or Bethesda.

## Limitations

- Profile suggestions are heuristics. Review them before export.
- Localized `FULL` names may appear as EditorIDs if string tables are not resolved.
- The audit can inspect plugin keyword arrays and RobCo INIs, but cannot fully predict custom F4SE plugins that mutate armor at runtime or every conditional/broad RobCo rule.
- If a referenced armor or VoiceFX keyword plugin is not loaded in the game, RobCo Patcher cannot resolve that reference.
- The Windows EXE is currently unsigned. See the Windows installation note above.

## AI development disclosure

Generative AI (OpenAI Codex) produced the majority of the 1.0.0 Python application code and GUI; the 2.0.0 Rust rewrite was built with OpenCode (NVIDIA NIM — GLM 5.3 Flash), covering its code, tests, and packaging automation. The application icon and the Nexus page banner/thumbnail feature an AI-generated, AI-enhanced ranger helmet based on a reference image of the Fallout: New Vegas elite ranger armor; the banner text, background, and other elements are not AI-generated. The project maintainer supplied requirements and design direction, tested iterative builds, reported defects, and directed corrections. See [`AI_DISCLOSURE.md`](AI_DISCLOSURE.md) for the detailed breakdown.

## Development and testing

```bash
cargo test --workspace
```

The Rust INI emitter is verified byte-identical to the 1.0.0 Python implementation:

```bash
python3 tools/parity_dump.py --check
```

The deprecated 1.0.0 Python edition is archived under [`python/`](python/) for reference (Python 3.10+ and Tkinter required).
