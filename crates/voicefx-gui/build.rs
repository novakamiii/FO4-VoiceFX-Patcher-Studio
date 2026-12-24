// SPDX-License-Identifier: GPL-3.0-only

//! Windows resource embedding for release packaging (CP-08): icon + version
//! metadata on the shipped EXE. Resource-bearing binaries trip AV heuristics
//! far less than resource-less ones. Fields mirror the retired
//! `windows_version_info.txt` from the 1.0.0 PyInstaller build; versions come
//! from the workspace version (single source).

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("ranger-icon.ico");
    resource.set(
        "FileDescription",
        "Fallout 4 VoiceFX and RobCo Patcher Configuration Tool",
    );
    resource.set("ProductName", "VoiceFX Patcher Studio");
    resource.set("CompanyName", "VoiceFX Patcher Studio");
    resource.set("OriginalFilename", "VoiceFX_Patcher_Studio.exe");
    resource.set("LegalCopyright", "Copyright (c) 2026");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let _ = resource.set("FileVersion", &version);
    let _ = resource.set("ProductVersion", &version);
    // Uses windres on the windows-gnu target; fails the build loudly if the
    // mingw binutils are missing rather than shipping a resource-less EXE.
    if let Err(err) = resource.compile() {
        panic!("failed to compile Windows resources: {err}");
    }
}
