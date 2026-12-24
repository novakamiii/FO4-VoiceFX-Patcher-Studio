# Changelog

## 2.0.0 - Rust rewrite

- Complete rewrite in Rust (egui/eframe interface, `voicefx-core` + `voicefx-gui` crates); no Python or Tkinter required.
- Same Fallout 4 plugin parsing, MO2 virtual-Data priority handling, and RobCo Patcher INI output. The INI emitter is verified byte-identical to the 1.0.0 implementation by an automated parity test (`tools/parity_dump.py --check`).
- Working scan cancellation: a running scan can actually be stopped (the 1.0.0 cancel handling never took effect).
- Conflict-audit fix: exact conflicts coming from other RobCo INIs are now detected for armor FormIDs containing the hex letters A–F (a 1.0.0 lookup bug silently missed them).
- Settings carry over from 1.0.0 (same file paths and keys on Windows and Linux).
- Export flows: pre-export audit with per-conflict choices, confirmations, standalone INI save, and MO2-ready mod creation with overwrite protection.
- Conflict-audit window presented as a sortable table.
- In-app credits section (VoiceFX Framework and RobCo Patcher with links) and a project-links footer.
- Application icon added.
- Windows executable is a native build; no PyInstaller runtime is bundled.
- Licensed under GNU General Public License v3.0 only (`GPL-3.0-only`); AI disclosure updated (see `AI_DISCLOSURE.md`).

## 1.0.0 - First public release

- Fallout 4 ESP/ESL/ESM scanner with ARMO and KYWD parsing.
- MO2 profile support, plugin activation awareness, and virtual Data priority resolution.
- Fallout 4 Data and additional-folder scanning.
- Searchable, categorized VoiceFX profile picker with built-in and discovered keyword profiles.
- Conservative headwear profile suggestions.
- Bulk profile assignment, selected-profile removal, and all-known-profile removal.
- Existing VoiceFX keyword and RobCo armor INI conflict audit.
- MO2-ready RobCo Patcher INI export and standalone INI export.
- Windows standalone GUI build workflow and Linux `run.sh` launcher.
- Licensed under GNU General Public License v3.0 only (`GPL-3.0-only`).
- Added public AI-development and AI-media disclosure for Nexus Mods distribution.
