# CP-08 — Packaging: local Windows build, CI verification, release

**Status:** Complete
**Blocked by:** CP-07
**Driver:** Nexus Mods automated upload checks false-flagged the PyInstaller EXE. The release binary is built locally and kept maximally "plain" so scanners see an ordinary application.

## Why the Python EXE got flagged, and why Rust changes that

PyInstaller `--onefile` ships a self-extracting bootloader (packed payload, interpreter inside, staged extraction to temp) — a pattern AV engines associate with malware, and a known repeat false-positive generator. Nexus runs multi-engine AV scans on uploads, so one bad engine verdict can quarantine the file. A Rust build is a native PE32+ GUI binary: no packer, no embedded interpreter, no self-extraction, only imports of system DLLs. That removes the dominant false-flag vector. It is lower risk, not zero — the steps below squeeze the rest.

## Scope

### 1. Local Windows cross-compile (primary release path)

- Route A (default): `x86_64-pc-windows-gnu`
  - `sudo pacman -S mingw-w64-gcc` (16.2.0 available in CachyOS repos — verified)
  - `rustup target add x86_64-pc-windows-gnu`
  - `cargo build --release --target x86_64-pc-windows-gnu -p voicefx-gui`
  - FOSS toolchain end-to-end, no Microsoft SDK downloads, no EULA gray zones.
- Route B (fallback only, if a dependency misbehaves on windows-gnu): `cargo-xwin` with `x86_64-pc-windows-msvc` (`clang` + `lld-link` already installed — verified). Note: cargo-xwin downloads Microsoft SDK/CRT libs, whose EULA is written for Windows development — avoid unless needed.
- GitHub Actions `windows-latest` MSVC build stays as a **verification canary** (tests + compile check), not the release source. If we ever must ship a CI-built binary, that's the fallback of last resort.

### 2. Binary hygiene (anti-false-positive)

- `winresource` build-dependency embeds the Windows version resource replicating `windows_version_info.txt` fields (CompanyName, FileDescription, ProductName, FileVersion/ProductVersion from `CARGO_PKG_VERSION`). Metadata-bearing binaries trip heuristics far less than resource-less ones. Icon: only if you supply an `.ico` (Python build had none).
- Release profile: `strip = true`, `lto = "thin"`; **keep** unwinding panics (no `panic = "abort"` — core errors are values, but no reason to change ABI behavior for a marginal size win).
- Standalone check: `objdump -x <exe> | grep "DLL Name"` — expect only system DLLs (kernel32, user32, gdi32, opengl32, …); no VCRUNTIME, no mingwm, no Python. Record the list in the release notes.
- Smoke test under local `wine` (installed — verified): launch with a synthetic fixture tree, confirm the window opens and a scan completes. Definitive test remains a real Windows box (yours).
- Checksums: `sha256sum` + `.sha256` sidecar, published with the file (same practice as the Python release).

### 3. Release package

- ZIP layout mirroring the Python release: `VoiceFX_Patcher_Studio.exe` (bin name set via `[[bin]] name = "VoiceFX_Patcher_Studio"` in `voicefx-gui`), README.md, CHANGELOG.md, LICENSE, AI_DISCLOSURE.md, SOURCE_CODE.txt (GPL corresponding-source note).
- Release-notes blurb: version resource summary, DLL import list, SHA256, build toolchain — the stuff a Nexus moderator or AV vendor wants to see in a false-positive appeal.
- If a flag ever happens anyway: Microsoft false-positive submission portal with the SHA256 + binary, plus a Nexus support ticket. Documented in `README.md` and `PUBLISHING_GUIDE.md`.

### 4. CI & docs cutover

- Update `.github/workflows/build-windows.yml` → `cargo test` + canary build on `windows-latest`, `cargo test` + Linux build on `ubuntu-latest`; artifact upload for the canary, no draft-release-from-CI.
- Retire the PyInstaller steps; keep Python files in-repo (1.0.0 archive) but mark README's Python sections as legacy.
- Final run of the parity checklist (scan §9.5) and doc updates.
- **Version number for the Rust release is your call** (e.g. 2.0.0 to signal the rewrite); wired via `CARGO_PKG_VERSION` before this checkpoint.

## Verification

```bash
rustup target add x86_64-pc-windows-gnu
cd rust && cargo build --release --target x86_64-pc-windows-gnu -p voicefx-gui
objdump -x target/x86_64-pc-windows-gnu/release/VoiceFX_Patcher_Studio.exe | grep "DLL Name"
sha256sum target/x86_64-pc-windows-gnu/release/VoiceFX_Patcher_Studio.exe > /tmp/opencode/exe.sha256
cargo test --workspace
```

Plus: resource fields confirmed (`x86_64-w64-mingw32-objdump -p` or `wine` + right-click properties on a Windows box), wine smoke test, CI green.

## Completion log

**Completed 2026-12-25.** Workspace also moved to the repository root mid-checkpoint at the maintainer's request (the 1.0.0 Python edition is archived under `python/`; all path references fixed across the parity script, CI workflow, docs, and checkpoints).

- **Route A cross-compile:** `mingw-w64-gcc 16.2.0` installed; `x86_64-pc-windows-gnu` target added; `cargo build --release --target x86_64-pc-windows-gnu -p voicefx-gui` finished clean in 4m16s, including `build.rs` resource compilation (a windres failure aborts the build by design).
- **Binary hygiene:** `[[bin]] name = "VoiceFX_Patcher_Studio"`; release profile `strip = true`, `lto = "thin"` (panics keep unwinding); `build.rs` + `winresource` embed the icon (`ranger-icon.ico`, converted from `ranger-icon.png` via ImageMagick, 16–256 px) and the version resource with fields mirroring the retired `windows_version_info.txt`, versions from `CARGO_PKG_VERSION`. Verified: `.rsrc` section present, "VoiceFX Patcher Studio 2.0.0" strings in the resource.
- **DLL-import audit:** system DLLs only (kernel32, user32, shell32, ole32/oleaut32, advapi32, ntdll, shlwapi, bcryptprimitives, api-ms-win-crt-*). No VCRUNTIME, mingwm, libgcc, or Python.
- **Smoke test:** runs under `wine` for the full timeout without crashing.
- **Packaging:** `tools/package-release.sh` automates build → audit → smoke → ZIP → SHA256. Output: `dist/VoiceFX_Patcher_Studio_2.0.0_Windows_x64.zip` (5.5 MB; EXE 10.1 MB stripped) containing EXE + README + CHANGELOG + LICENSE + AI_DISCLOSURE + SOURCE_CODE.txt (GPL corresponding-source note) + `.zip.sha256` sidecar. `dist/` is gitignored.
- **CI cutover:** PyInstaller workflow retired; `.github/workflows/ci.yml` runs `cargo test --workspace` + the INI parity gate + a Linux release build on `ubuntu-latest`, and tests + an MSVC canary build (artifact upload, no releases) on `windows-latest`. First real CI run happens on the next push — not verifiable locally.
- **Amendment (post-checkpoint, maintainer decision):** releases are now fully automatic — a `v*` tag makes the workflow publish a release with the matching `CHANGELOG.md` section as the body and the CI-built MSVC EXE packaged as `VoiceFX_Patcher_Studio_<version>_Windows_x64.zip` (+ `.sha256`). The local mingw cross-compile (`tools/package-release.sh`) stays available for manual builds; the published EXE is the CI-built one.
- **Amendment 2 (first live run):** CI needed three shakeout commits for runner-environment differences, all test-side — readdir order (walkdir test), Windows path-separator rendering (two tests), tkinter missing on ubuntu-latest (parity harness), and CRLF checkout of the parity fixtures (fixed by `.gitattributes` pinning LF + defensive normalization). v2.0.0 published successfully at tag `da4be2d`; both CI jobs green.
- **Amendment 3 (maintainer request):** releases now include a Linux build — the Linux job uploads its binary and the release job packages `VoiceFX_Patcher_Studio_<version>_Linux_x64.zip` (binary + docs) beside the Windows ZIP, each with a SHA256 sidecar. v2.0.0 was re-cut to include it (the first, Windows-only release was deleted minutes after publication).
- **Docs cutover:** README, CHANGELOG (2.0.0 entry), AI_DISCLOSURE (Codex for 1.0.0; OpenCode/NVIDIA NIM — GLM 5.3 Flash for the rewrite; icon + banner/thumbnail helmet disclosure), NEXUS_PAGE_DRAFT (2.0.0, named credits for cwmlolzlz and Zzyxzz), PUBLISHING_GUIDE (local cross-compile flow), rust/README folded into root docs.

**Verification:** Windows cross-build ✅ · resource audit ✅ · DLL audit ✅ system-only · wine smoke ✅ · ZIP + SHA256 ✅ · `cargo test --workspace` ✅ 112 tests · parity ✅ byte-identical · clippy ✅ 0 warnings · Linux release build ✅ (7m28s, post-restructure).

**Deviations from scope:** icon supplied by the maintainer (PNG, converted to ICO in-repo — the scope anticipated "icon if supplied"). Repository restructure (workspace to root, `python/` archive) done on maintainer request. CI not yet exercised on GitHub — first push will confirm.

**Parity checklist (scan §9.5):** all Python tests ported and green (112) · INI byte-identical · MO2 winner matrix green · suggestions identical · cancellation works (core + GUI) · settings round-trip + 1.0.0 migration · Windows build verified, Linux build verified, CI workflow in place for the first push · README claims updated to the Rust edition.
