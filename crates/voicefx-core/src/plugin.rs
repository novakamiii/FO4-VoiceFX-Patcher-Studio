// SPDX-License-Identifier: GPL-3.0-only

//! ESP/ESL/ESM plugin parsing: the TES4 header (CP-01) and the full record
//! walk — Python `parse_plugin` and its helpers (lines 101–302).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use thiserror::Error;

use crate::constants::{DELETED_RECORD_FLAG, GROUP_HEADER_SIZE, RECORD_HEADER_SIZE};
use crate::formid::{is_plugin_owned, FormRef};
use crate::subrecord::{
    iter_subrecords, record_payload, sig_text, RecordPayloadError, Sig, SubrecordError,
};
use crate::text::decode_text;

/// Where a scanned plugin file came from (Python used plain strings; the
/// labels are preserved for table display and warning text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginSource {
    Folder,
    Mo2,
    Mo2Overwrite,
    Fallout4Data,
    AdditionalFolder,
}

impl PluginSource {
    /// The exact label the Python app used for this source.
    pub fn label(self) -> &'static str {
        match self {
            PluginSource::Folder => "Folder",
            PluginSource::Mo2 => "MO2",
            PluginSource::Mo2Overwrite => "MO2 Overwrite",
            PluginSource::Fallout4Data => "Fallout 4 Data",
            PluginSource::AdditionalFolder => "Additional folder",
        }
    }
}

#[derive(Debug, Error)]
pub enum PluginParseError {
    #[error(transparent)]
    Header(#[from] PluginHeaderError),
    #[error(transparent)]
    Payload(#[from] RecordPayloadError),
    #[error(transparent)]
    Subrecord(#[from] SubrecordError),
    #[error("bad GRUP bounds at 0x{offset:X}")]
    BadGroupBounds { offset: usize },
    #[error("record {0} exceeds its group at 0x{1:X}")]
    RecordExceedsGroup(String, usize),
    #[error("unexpected trailing data at 0x{offset:X}")]
    TrailingGroupData { offset: usize },
    /// The scan was cancelled mid-parse (fix for the Python dead-cancellation
    /// defect — see CP-06). Callers check the cancel flag and skip warnings.
    #[error("scan cancelled")]
    Cancelled,
}

#[derive(Debug, Error)]
pub enum PluginReadError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Parse(#[from] PluginParseError),
}

/// One editable plugin record (Python `PluginRecord`, lines 121–135).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginRecord {
    pub signature: String,
    pub raw_form_id: u32,
    /// Six-digit uppercase hex of the plugin-local FormID.
    pub local_form_id: String,
    pub editor_id: String,
    pub display_name: String,
}

impl PluginRecord {
    /// Casefolded search text — Python `searchable` (editor_id + FULL name).
    pub fn searchable(&self) -> String {
        format!("{} {}", self.editor_id, self.display_name).to_lowercase()
    }

    /// Display fallback chain — Python `label` (FULL name → EDID → placeholder).
    pub fn label(&self) -> &str {
        if !self.display_name.is_empty() {
            &self.display_name
        } else if !self.editor_id.is_empty() {
            &self.editor_id
        } else {
            "<unnamed record>"
        }
    }
}

/// A VoiceFX keyword already present on an armor record in some plugin
/// (Python `ExistingArmorKeyword`, lines 138–150).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistingArmorKeyword {
    /// The armor the keyword is attached to, resolved to its owning plugin.
    pub armor: FormRef,
    /// The keyword FormID, resolved to its owning plugin.
    pub keyword_ref: FormRef,
    /// The plugin file the record was found in.
    pub patch_plugin: String,
    pub source: PluginSource,
    pub mod_name: String,
    pub active: Option<bool>,
}

/// A parsed plugin file (Python `PluginInfo`, lines 171–190). `path` and the
/// unused `warning` field of the Python model were dropped — the file name
/// is what every consumer actually uses; the path stays with the candidate
/// in the MO2 layer.
#[derive(Debug, Clone)]
pub struct PluginInfo {
    pub name: String,
    pub source: PluginSource,
    pub mod_name: String,
    pub header_flags: u32,
    pub masters: Vec<String>,
    pub records: Vec<PluginRecord>,
    pub armor_keyword_refs: Vec<ExistingArmorKeyword>,
    pub active: Option<bool>,
}

/// The parsed TES4 header: plugin header flags, the master list in declared
/// order, and the byte offset where record groups begin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginHeader {
    pub flags: u32,
    pub masters: Vec<String>,
    pub records_start: usize,
}

/// Parse the TES4 header of an in-memory plugin file.
pub fn parse_plugin_header(data: &[u8]) -> Result<PluginHeader, PluginHeaderError> {
    if data.len() < RECORD_HEADER_SIZE || &data[..4] != b"TES4" {
        return Err(PluginHeaderError::NotATes4Plugin);
    }
    let header_size = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
    let flags = u32::from_le_bytes(data[8..12].try_into().unwrap());
    let records_start = RECORD_HEADER_SIZE + header_size;
    if records_start > data.len() {
        return Err(PluginHeaderError::InvalidHeaderSize);
    }
    let masters = iter_subrecords(&data[RECORD_HEADER_SIZE..records_start])?
        .into_iter()
        .filter(|(sig, _)| *sig == *b"MAST")
        .map(|(_, payload)| decode_text(payload))
        .collect();
    Ok(PluginHeader {
        flags,
        masters,
        records_start,
    })
}

#[derive(Debug, Error)]
pub enum PluginHeaderError {
    #[error("not a valid TES4 plugin")]
    NotATes4Plugin,
    #[error("invalid TES4 header size")]
    InvalidHeaderSize,
    #[error(transparent)]
    Subrecord(#[from] SubrecordError),
}

/// Extract `(editor_id, display_name)` from a record payload (Python
/// `decode_record_fields`, lines 101–118). The first `EDID` wins; a 4-byte
/// `FULL` payload is a localized string-table ID and is skipped.
pub fn decode_record_fields(
    payload: &[u8],
    flags: u32,
) -> Result<(String, String), PluginParseError> {
    let data = record_payload(payload, flags)?;
    let mut edid = String::new();
    let mut full = String::new();
    for (sig, body) in iter_subrecords(&data)? {
        if sig == *b"EDID" && edid.is_empty() {
            edid = decode_text(body);
        } else if sig == *b"FULL" && full.is_empty() && body.len() != 4 {
            full = decode_text(body);
        }
    }
    Ok((edid, full))
}

/// Collect the keyword FormRefs from an ARMO record's `KWDA` arrays (Python
/// `parse_armor_keyword_refs`, lines 243–254). Trailing bytes shorter than
/// four are ignored; unresolvable refs are skipped.
pub fn parse_armor_keyword_refs(
    payload: &[u8],
    flags: u32,
    masters: &[String],
    plugin_name: &str,
) -> Result<Vec<FormRef>, PluginParseError> {
    let data = record_payload(payload, flags)?;
    let mut refs = Vec::new();
    for (sig, body) in iter_subrecords(&data)? {
        if sig != *b"KWDA" {
            continue;
        }
        // `chunks_exact` drops the trailing remainder, matching Python's
        // `len - len % 4` usable-length computation.
        for chunk in body.chunks_exact(4) {
            let raw = u32::from_le_bytes(chunk.try_into().unwrap());
            if let Some(reference) = FormRef::resolve(raw, masters, plugin_name) {
                refs.push(reference);
            }
        }
    }
    Ok(refs)
}

/// Parse an in-memory plugin: TES4 header plus the recursive GRUP walk over
/// `ARMO`/`KYWD` records (Python `parse_plugin`, lines 257–302).
///
/// Keyword references are collected for every non-deleted ARMO record —
/// including overrides, whose armor FormID resolves to the original owning
/// plugin. Only plugin-owned records enter the editable list.
///
/// `cancel` is checked per record during the walk; when set, the walk stops
/// early with [`PluginParseError::Cancelled`].
pub fn parse_plugin(
    data: &[u8],
    plugin_name: &str,
    source: PluginSource,
    mod_name: &str,
    cancel: Option<&AtomicBool>,
) -> Result<PluginInfo, PluginParseError> {
    let header = parse_plugin_header(data)?;
    let masters = header.masters;
    let mut info = PluginInfo {
        name: plugin_name.to_owned(),
        source,
        mod_name: mod_name.to_owned(),
        header_flags: header.flags,
        masters: masters.clone(),
        records: Vec::new(),
        armor_keyword_refs: Vec::new(),
        active: None,
    };
    walk(
        data,
        header.records_start,
        data.len(),
        header.flags,
        &masters,
        plugin_name,
        source,
        mod_name,
        cancel,
        &mut info,
    )?;
    Ok(info)
}

/// Read a plugin file from disk and parse it (Python `parse_plugin(path)`).
pub fn parse_plugin_file(
    path: &Path,
    source: PluginSource,
    mod_name: &str,
    cancel: Option<&AtomicBool>,
) -> Result<PluginInfo, PluginReadError> {
    let data = std::fs::read(path)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    Ok(parse_plugin(&data, name, source, mod_name, cancel)?)
}

/// The recursive GRUP walk (Python's inner `walk` function, lines 262–301).
/// Records are examined only when the deleted flag (`0x20`) is clear.
#[allow(clippy::too_many_arguments)]
fn walk(
    data: &[u8],
    pos: usize,
    limit: usize,
    header_flags: u32,
    masters: &[String],
    plugin_name: &str,
    source: PluginSource,
    mod_name: &str,
    cancel: Option<&AtomicBool>,
    info: &mut PluginInfo,
) -> Result<(), PluginParseError> {
    let mut pos = pos;
    while pos + 8 <= limit {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(PluginParseError::Cancelled);
        }
        let sig: Sig = data[pos..pos + 4].try_into().unwrap();
        let block_size = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        if sig == *b"GRUP" {
            if block_size < GROUP_HEADER_SIZE || pos + block_size > limit {
                return Err(PluginParseError::BadGroupBounds { offset: pos });
            }
            walk(
                data,
                pos + GROUP_HEADER_SIZE,
                pos + block_size,
                header_flags,
                masters,
                plugin_name,
                source,
                mod_name,
                cancel,
                info,
            )?;
            pos += block_size;
            continue;
        }
        if pos + RECORD_HEADER_SIZE + block_size > limit {
            return Err(PluginParseError::RecordExceedsGroup(sig_text(&sig), pos));
        }
        let rec_flags = u32::from_le_bytes(data[pos + 8..pos + 12].try_into().unwrap());
        let raw_form_id = u32::from_le_bytes(data[pos + 12..pos + 16].try_into().unwrap());
        if (sig == *b"ARMO" || sig == *b"KYWD") && rec_flags & DELETED_RECORD_FLAG == 0 {
            let payload = &data[pos + RECORD_HEADER_SIZE..pos + RECORD_HEADER_SIZE + block_size];
            if sig == *b"ARMO" {
                if let Some(armor) = FormRef::resolve(raw_form_id, masters, plugin_name) {
                    for keyword_ref in
                        parse_armor_keyword_refs(payload, rec_flags, masters, plugin_name)?
                    {
                        info.armor_keyword_refs.push(ExistingArmorKeyword {
                            armor: armor.clone(),
                            keyword_ref,
                            patch_plugin: plugin_name.to_owned(),
                            source,
                            mod_name: mod_name.to_owned(),
                            active: info.active,
                        });
                    }
                }
            }
            // Only plugin-owned records belong in the editable list.
            if is_plugin_owned(raw_form_id, header_flags, masters.len()) {
                let (edid, full) = decode_record_fields(payload, rec_flags)?;
                info.records.push(PluginRecord {
                    signature: sig.iter().map(|&b| b as char).collect(),
                    raw_form_id,
                    local_form_id: format!("{:06X}", raw_form_id & 0x00FF_FFFF),
                    editor_id: edid,
                    display_name: full,
                });
            }
        }
        pos += RECORD_HEADER_SIZE + block_size;
    }
    if pos != limit && data[pos..limit].iter().any(|&b| b != 0) {
        return Err(PluginParseError::TrailingGroupData { offset: pos });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_flags_and_masters_in_order() {
        let data = tes4_record(0x0000_0200, &["Fallout4.esm", "DLCRobot.esm"]);
        let header = parse_plugin_header(&data).unwrap();
        assert_eq!(header.flags, 0x0000_0200);
        assert_eq!(header.masters, ["Fallout4.esm", "DLCRobot.esm"]);
        assert_eq!(header.records_start, data.len());
    }

    #[test]
    fn rejects_wrong_magic_and_short_input() {
        let mut data = tes4_record(0, &[]);
        data[0] = b'X';
        assert!(matches!(
            parse_plugin_header(&data),
            Err(PluginHeaderError::NotATes4Plugin)
        ));
        assert!(matches!(
            parse_plugin_header(&data[..10]),
            Err(PluginHeaderError::NotATes4Plugin)
        ));
    }

    #[test]
    fn rejects_header_size_overrun() {
        let mut data = tes4_record(0, &["Fallout4.esm"]);
        // The header-size field sits at offset 4.
        data[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            parse_plugin_header(&data),
            Err(PluginHeaderError::InvalidHeaderSize)
        ));
    }

    #[test]
    fn searchable_and_label_fall_back() {
        let named = PluginRecord {
            signature: "ARMO".to_owned(),
            raw_form_id: 1,
            local_form_id: "000001".to_owned(),
            editor_id: "armo_X".to_owned(),
            display_name: String::new(),
        };
        assert_eq!(named.label(), "armo_X");
        assert_eq!(named.searchable(), "armo_x ");
        let bare = PluginRecord {
            editor_id: String::new(),
            display_name: String::new(),
            ..named
        };
        assert_eq!(bare.label(), "<unnamed record>");
    }

    /// Build a bare TES4 record (no trailing GRUP) with MAST subrecords.
    fn tes4_record(flags: u32, masters: &[&str]) -> Vec<u8> {
        let mut payload = Vec::new();
        for name in masters {
            let mut mast = name.as_bytes().to_vec();
            mast.push(0);
            payload.extend_from_slice(b"MAST");
            payload.extend_from_slice(&(mast.len() as u16).to_le_bytes());
            payload.extend_from_slice(&mast);
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"TES4");
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // form id
        out.extend_from_slice(&0u32.to_le_bytes()); // version-control info
        out.extend_from_slice(&44u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&payload);
        out
    }
}
