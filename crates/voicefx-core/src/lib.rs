// SPDX-License-Identifier: GPL-3.0-only

//! VoiceFX Patcher Studio core: Fallout 4 ESP/ESL/ESM parsing, MO2
//! virtual-Data resolution, VoiceFX profile handling, RobCo Patcher INI
//! parsing/emission, and the conflict audit.
//!
//! Every module below is a scaffold until its checkpoint lands:
//! CP-01 constants/text/subrecord/formid · CP-02 plugin · CP-03 mo2 ·
//! CP-04 profiles/suggest · CP-05 robco/ini/audit.
//! See checkpoints/ and RUST_REWRITE_PLAN.md at the repository root.

pub mod audit;
pub mod constants;
pub mod export;
pub mod formid;
pub mod ini;
pub mod mo2;
pub mod plugin;
pub mod profiles;
pub mod robco;
pub mod subrecord;
pub mod suggest;
pub mod text;
