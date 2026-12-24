#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Build the Windows release EXE, run the AV-hygiene checks, and package the
# release ZIP (see PUBLISHING_GUIDE.md). Usage: tools/package-release.sh
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET="x86_64-pc-windows-gnu"
EXE="target/${TARGET}/release/VoiceFX_Patcher_Studio.exe"
VERSION=$(grep -m1 '^version = "' Cargo.toml | sed 's/version = "\(.*\)"/\1/')
DIST="dist"
ZIP_BASE="VoiceFX_Patcher_Studio_${VERSION}_Windows_x64"

command -v x86_64-w64-mingw32-windres >/dev/null || {
    echo "mingw-w64-gcc is not installed (needs x86_64-w64-mingw32-windres)."
    echo "Install it with: sudo pacman -S mingw-w64-gcc"
    exit 1
}

echo "== Cross-compiling ${TARGET} (release) =="
cargo build --release --target "${TARGET}" -p voicefx-gui

echo "== DLL import audit (expect system DLLs only) =="
DLLS=$(objdump -x "${EXE}" | grep "DLL Name" || true)
echo "${DLLS}"
if echo "${DLLS}" | grep -qiE "vcruntime|mingwm|python|libgcc"; then
    echo "FAIL: unexpected runtime DLL dependency found."
    exit 1
fi

echo "== Smoke test under wine (8 s) =="
timeout 8 wine "${EXE}" >/dev/null 2>&1 && echo "FAIL: exited before timeout" || code=$?
if [ "${code:-124}" -ne 124 ]; then
    echo "FAIL: wine smoke test exited with code ${code:-?}"
    exit 1
fi
echo "smoke OK"

echo "== Packaging =="
rm -rf "${DIST}"
mkdir -p "${DIST}/${ZIP_BASE}"
cp "${EXE}" "${DIST}/${ZIP_BASE}/VoiceFX_Patcher_Studio.exe"
cp README.md CHANGELOG.md LICENSE AI_DISCLOSURE.md "${DIST}/${ZIP_BASE}/"
cat > "${DIST}/${ZIP_BASE}/SOURCE_CODE.txt" <<EOF
Corresponding source code for this binary release:
https://github.com/novakamiii/FO4-VoiceFX-Patcher-Studio/tree/v${VERSION}

The complete source is distributed alongside this Windows package in the
same release, and the repository carries the full history.
EOF
(cd "${DIST}" && zip -qr "${ZIP_BASE}.zip" "${ZIP_BASE}")
sha256sum "${DIST}/${ZIP_BASE}.zip" > "${DIST}/${ZIP_BASE}.zip.sha256"

echo "== Done =="
ls -la "${DIST}"
cat "${DIST}/${ZIP_BASE}.zip.sha256"
