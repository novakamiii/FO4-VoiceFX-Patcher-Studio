# VoiceFX Patcher Studio 1.0.0

A desktop utility for Fallout 4 that scans ESP/ESL/ESM plugins, assigns or removes VoiceFX Framework armor profiles, audits existing VoiceFX/RobCo assignments, and exports RobCo Patcher armor INI files.

**License:** GNU General Public License v3.0 only (`GPL-3.0-only`). See [`LICENSE`](LICENSE) for the complete terms.

**Windows users:** download the standalone `VoiceFX_Patcher_Studio.exe` package from the [GitHub Releases](https://github.com/YOUR_GITHUB_USERNAME/VoiceFX-Patcher-Studio/releases) page. Python does not need to be installed.

**Linux users:** use `run.sh`. Python 3.10+ and Tkinter are required; the application has no third-party runtime Python dependencies.

## What it does

- Scans Mod Organizer 2 (MO2) instances, Fallout 4 `Data`, and an additional plugin folder.
- Reads ESP, ESL, and ESM plugin records, including armor records and their keyword arrays.
- Resolves overwritten plugin copies using MO2's active profile and left-pane priority information.
- Discovers VoiceFX profile keywords and provides a searchable, category-filtered profile picker.
- Suggests profiles for headwear records; suggestions are conservative and can be changed manually.
- Assigns a selected VoiceFX profile to one or more armor records.
- Removes one selected profile or all known VoiceFX profiles from selected armor records.
- Audits existing plugin keywords and RobCo Patcher armor INIs for exact and possible broad conflicts.
- Exports a RobCo Patcher INI or creates an MO2-ready patch mod.

The app only reads plugin files and writes its own INI/configuration output. It does not edit ESP/ESL/ESM files or redistribute assets from other mods. It does not contact the internet.

## Windows installation

1. Download `VoiceFX_Patcher_Studio_1.0.0_Windows_x64.zip` from the latest GitHub Release or the Nexus Mods file page.
2. Extract the ZIP to a normal folder (do not run the EXE from inside the ZIP).
3. Double-click `VoiceFX_Patcher_Studio.exe`.

The Windows EXE is built with PyInstaller as a self-contained, single-file GUI application. End users do not need to install Python or pip packages. On first launch, Windows may display a SmartScreen warning because the executable is not code-signed. Only run it if it came from the project's official release page and its checksum matches the published checksum, when provided.

## Linux installation

Requirements:

- Python 3.10 or newer
- Tkinter

On Arch/CachyOS, install Tkinter if `import tkinter` fails:

```bash
sudo pacman -S tk
```

Extract the source ZIP, then run:

```bash
chmod +x run.sh
./run.sh
```

Or start it directly:

```bash
python3 voicefx_patcher_studio.py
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

## Dependencies and credits

- VoiceFX Framework supplies the in-game audio profiles.
- RobCo Patcher applies the generated INI changes at runtime.
- MO2 support reads MO2 profile metadata; MO2 itself is optional.

This application is an independent utility. It is not affiliated with or endorsed by the authors of VoiceFX Framework, RobCo Patcher, Mod Organizer 2, or Bethesda.

## Limitations

- Profile suggestions are heuristics. Review them before export.
- Localized `FULL` names may appear as EditorIDs if string tables are not resolved.
- The audit can inspect plugin keyword arrays and RobCo INIs, but cannot fully predict custom F4SE plugins that mutate armor at runtime or every conditional/broad RobCo rule.
- If a referenced armor or VoiceFX keyword plugin is not loaded in the game, RobCo Patcher cannot resolve that reference.
- The Windows EXE is currently unsigned. See the Windows installation note above.

## AI development disclosure

Generative AI (OpenAI Codex) was used extensively to generate and revise the majority of the Python application code and GUI. AI was also used for tests, defect analysis, packaging/release automation, and documentation. The project maintainer supplied requirements and design direction, tested iterative builds, reported defects, reviewed changes, and directed corrections. The appropriate Nexus Mods classifications are **AI-Generated Content** for the majority-AI-generated code/UI and **AI Media** for the AI-drafted page description. No AI-generated in-game voice lines, audio, textures, meshes, or other game assets are included. See [`AI_DISCLOSURE.md`](AI_DISCLOSURE.md) for the detailed breakdown.

## Development and testing

Run the regression suite:

```bash
python3 -m unittest -v test_core.py
```

Runtime dependencies: Python standard library and Tkinter only.

To build the Windows EXE locally on Windows, run `build_windows.bat`. The GitHub Actions workflow also builds a Windows x64 release package when a `v*` tag is pushed.
