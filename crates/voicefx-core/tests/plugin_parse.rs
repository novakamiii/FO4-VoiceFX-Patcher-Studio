// SPDX-License-Identifier: GPL-3.0-only

//! Full plugin-parsing tests: the three ported Python tests from
//! `test_core.py` plus the malformed/compressed coverage the Python suite
//! lacked (scan §6 gap list).

mod common;

use std::path::Path;

use common::{concat, make_plugin, make_plugin_bytes, record, subrecord, zlib_compress};
use voicefx_core::constants::{COMPRESSED_RECORD_FLAG, ESL_HEADER_FLAG};
use voicefx_core::plugin::{
    parse_plugin, parse_plugin_file, PluginParseError, PluginReadError, PluginSource,
};
use voicefx_core::subrecord::RecordPayloadError;

/// Ported: `test_esl_owned_form_and_override_filter`.
#[test]
fn esl_owned_form_and_override_filter() {
    let data = make_plugin_bytes(
        ESL_HEADER_FLAG,
        &["Fallout4.esm"],
        &[
            record(
                "ARMO",
                0x0100_080B,
                &concat(&[
                    subrecord("EDID", b"armo_TestHelmet\x00"),
                    subrecord("FULL", b"Test Helmet\x00"),
                ]),
                0,
            ),
            record(
                "ARMO",
                0x0000_08F6,
                &subrecord("EDID", b"armo_OverrideHelmet\x00"),
                0,
            ),
        ],
    );
    let info = parse_plugin(&data, "Example.esl", PluginSource::Folder, "", None).unwrap();
    let locals: Vec<&str> = info
        .records
        .iter()
        .map(|r| r.local_form_id.as_str())
        .collect();
    assert_eq!(locals, ["00080B"]);
    assert_eq!(info.records[0].display_name, "Test Helmet");
}

/// Ported: `test_full_plugin_owned_form_detection`.
#[test]
fn full_plugin_owned_form_detection() {
    let data = make_plugin_bytes(
        0,
        &["Fallout4.esm"],
        &[
            record("ARMO", 0x0101_2345, &subrecord("EDID", b"armo_Test\x00"), 0),
            record(
                "ARMO",
                0x0001_2345,
                &subrecord("EDID", b"armo_Override\x00"),
                0,
            ),
        ],
    );
    let info = parse_plugin(&data, "NormalMod.esp", PluginSource::Folder, "", None).unwrap();
    let locals: Vec<&str> = info
        .records
        .iter()
        .map(|r| r.local_form_id.as_str())
        .collect();
    assert_eq!(locals, ["012345"]);
}

/// Ported: `test_existing_voicefx_keyword_in_plugin_armor_record`.
#[test]
fn existing_voicefx_keyword_in_plugin_armor_record() {
    let data = make_plugin_bytes(
        0,
        &["VoiceFXFramework.esp"],
        &[record(
            "ARMO",
            0x0100_0010,
            &concat(&[
                subrecord("EDID", b"armo_TestHelmet\x00"),
                subrecord("FULL", b"Test Helmet\x00"),
                subrecord("KWDA", &0x0000_100Bu32.to_le_bytes()),
            ]),
            0,
        )],
    );
    let mut info = parse_plugin(&data, "Patch.esp", PluginSource::Folder, "", None).unwrap();
    info.active = Some(true);
    for reference in &mut info.armor_keyword_refs {
        reference.active = Some(true);
    }
    assert_eq!(info.armor_keyword_refs.len(), 1);
    let found = &info.armor_keyword_refs[0];
    assert_eq!(found.armor.plugin, "Patch.esp");
    assert_eq!(found.armor.local_id(), "000010");
    assert_eq!(found.keyword_ref.to_string(), "VoiceFXFramework.esp|00100B");
}

/// New: override ARMO records still contribute keyword references, attributed
/// to the original owning plugin — the audit's data source.
#[test]
fn override_armor_keywords_attribute_to_resolved_owner() {
    let payload = concat(&[
        subrecord("EDID", b"armo_OverridePatch\x00"),
        subrecord("KWDA", &0x0000_100Bu32.to_le_bytes()),
    ]);
    let data = make_plugin_bytes(
        0,
        &["Fallout4.esm"],
        &[record("ARMO", 0x0000_08F6, &payload, 0)],
    );
    let info = parse_plugin(&data, "Patch.esp", PluginSource::Folder, "", None).unwrap();
    assert!(info.records.is_empty());
    assert_eq!(info.armor_keyword_refs.len(), 1);
    assert_eq!(
        info.armor_keyword_refs[0].armor.to_string(),
        "Fallout4.esm|0008F6"
    );
}

/// New: compressed (flag 0x00040000) record payloads decompress.
#[test]
fn compressed_armo_record_parses() {
    let inner = concat(&[
        subrecord("EDID", b"armo_Compressed\x00"),
        subrecord("FULL", b"Compressed Helmet\x00"),
    ]);
    let mut payload = (inner.len() as u32).to_le_bytes().to_vec();
    payload.extend(zlib_compress(&inner));
    let data = make_plugin_bytes(
        0,
        &["Fallout4.esm"],
        &[record(
            "ARMO",
            0x0100_0001,
            &payload,
            COMPRESSED_RECORD_FLAG,
        )],
    );
    let info = parse_plugin(&data, "C.esp", PluginSource::Folder, "", None).unwrap();
    assert_eq!(info.records.len(), 1);
    assert_eq!(info.records[0].display_name, "Compressed Helmet");
}

/// New: a compressed record whose size prefix lies is an error.
#[test]
fn corrupted_compressed_record_errors() {
    let mut payload = 99u32.to_le_bytes().to_vec();
    payload.extend(zlib_compress(b"tiny"));
    let data = make_plugin_bytes(
        0,
        &["Fallout4.esm"],
        &[record(
            "ARMO",
            0x0100_0001,
            &payload,
            COMPRESSED_RECORD_FLAG,
        )],
    );
    let err = parse_plugin(&data, "C.esp", PluginSource::Folder, "", None).unwrap_err();
    assert!(matches!(
        err,
        PluginParseError::Payload(RecordPayloadError::SizeMismatch {
            expected: 99,
            actual: 4
        })
    ));
}

/// New: XXXX extended-size subrecords parse through the full walk.
#[test]
fn xxxx_extended_kywd_record_parses() {
    let edid = b"VoiceFX_Cyber\x00";
    let mut kywd = Vec::new();
    kywd.extend_from_slice(b"XXXX");
    kywd.extend_from_slice(&4u16.to_le_bytes()); // the XXXX subrecord's own size
    kywd.extend_from_slice(&(edid.len() as u32).to_le_bytes());
    kywd.extend_from_slice(b"EDID");
    kywd.extend_from_slice(&0u16.to_le_bytes()); // size ignored after XXXX
    kywd.extend_from_slice(edid);
    let data = make_plugin_bytes(
        0,
        &["Fallout4.esm"],
        &[record("KYWD", 0x0100_0020, &kywd, 0)],
    );
    let info = parse_plugin(&data, "K.esp", PluginSource::Folder, "", None).unwrap();
    assert_eq!(info.records.len(), 1);
    assert_eq!(info.records[0].signature, "KYWD");
    assert_eq!(info.records[0].editor_id, "VoiceFX_Cyber");
}

/// New: deleted records (flag 0x20) are excluded from both lists.
#[test]
fn deleted_records_are_skipped_entirely() {
    let payload = concat(&[
        subrecord("EDID", b"armo_Deleted\x00"),
        subrecord("KWDA", &0x0000_100Bu32.to_le_bytes()),
    ]);
    let data = make_plugin_bytes(
        0,
        &["Fallout4.esm"],
        &[record("ARMO", 0x0100_0001, &payload, 0x20)],
    );
    let info = parse_plugin(&data, "D.esp", PluginSource::Folder, "", None).unwrap();
    assert!(info.records.is_empty());
    assert!(info.armor_keyword_refs.is_empty());
}

/// New: KWDA references beyond the plugin's own index are skipped silently.
#[test]
fn unresolvable_kwda_refs_are_skipped() {
    let mut kwda = Vec::new();
    kwda.extend_from_slice(&0x0000_100Bu32.to_le_bytes()); // master keyword
    kwda.extend_from_slice(&0x0200_0001u32.to_le_bytes()); // owner byte 2 > 1 master
    let payload = concat(&[subrecord("EDID", b"armo_X\x00"), subrecord("KWDA", &kwda)]);
    let data = make_plugin_bytes(
        0,
        &["VoiceFXFramework.esp"],
        &[record("ARMO", 0x0100_0001, &payload, 0)],
    );
    let info = parse_plugin(&data, "P.esp", PluginSource::Folder, "", None).unwrap();
    assert_eq!(info.armor_keyword_refs.len(), 1);
    assert_eq!(
        info.armor_keyword_refs[0].keyword_ref.to_string(),
        "VoiceFXFramework.esp|00100B"
    );
}

/// New: nested GRUP structures are walked recursively.
#[test]
fn nested_groups_are_walked() {
    let inner = grup(
        b"ARMO",
        &[record(
            "ARMO",
            0x0100_0005,
            &subrecord("EDID", b"armo_Nested\x00"),
            0,
        )],
    );
    let outer = grup(b"ARMO", &[inner]);
    // One master so the owner byte (1) can match the master count.
    let mut data = record("TES4", 0, &subrecord("MAST", b"Fallout4.esm\x00"), 0);
    data.extend_from_slice(&outer);
    let info = parse_plugin(&data, "N.esp", PluginSource::Folder, "", None).unwrap();
    assert_eq!(info.records.len(), 1);
    assert_eq!(info.records[0].editor_id, "armo_Nested");
}

/// Build a GRUP block with the same header layout as the Python fixtures.
fn grup(label: &[u8], contents: &[Vec<u8>]) -> Vec<u8> {
    let body_len: usize = contents.iter().map(Vec::len).sum();
    let mut out = b"GRUP".to_vec();
    out.extend_from_slice(&((24 + body_len) as u32).to_le_bytes());
    out.extend_from_slice(label);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    for part in contents {
        out.extend_from_slice(part);
    }
    out
}

/// New: malformed GRUP bounds carry the Python-style message.
#[test]
fn malformed_group_bounds_carry_python_messages() {
    let mut data = record("TES4", 0, &[], 0);
    data.extend_from_slice(b"GRUP");
    data.extend_from_slice(&10_000u32.to_le_bytes());
    data.extend_from_slice(&[0u8; 8]);
    let err = parse_plugin(&data, "Bad.esp", PluginSource::Folder, "", None).unwrap_err();
    assert!(
        err.to_string().starts_with("bad GRUP bounds at 0x"),
        "{err}"
    );
}

/// New: a record that outgrows its group is an error with the Python-style
/// message (the group bound itself stays consistent with the file).
#[test]
fn record_exceeding_group_errors() {
    // A full 28-byte record whose size field claims 5 payload bytes while
    // only 4 exist, inside a consistently-sized GRUP.
    let mut inner = record("ARMO", 0x0100_0001, &[0, 0, 0, 0], 0);
    inner[4..8].copy_from_slice(&5u32.to_le_bytes());
    let mut data = record("TES4", 0, &[], 0);
    data.extend_from_slice(&grup(b"ARMO", &[inner]));
    let err = parse_plugin(&data, "Bad.esp", PluginSource::Folder, "", None).unwrap_err();
    assert!(
        err.to_string()
            .starts_with("record ARMO exceeds its group at 0x"),
        "{err}"
    );
}

/// New: nonzero trailing bytes inside a group are an error.
#[test]
fn nonzero_trailing_group_data_errors() {
    let mut data = record("TES4", 0, &[], 0);
    data.extend_from_slice(b"GRUP");
    data.extend_from_slice(&27u32.to_le_bytes()); // 24 header + 3 stray bytes
    data.extend_from_slice(&[0u8; 16]);
    data.extend_from_slice(&[0xAA, 0xBB, 0xCC]);
    let err = parse_plugin(&data, "Bad.esp", PluginSource::Folder, "", None).unwrap_err();
    assert!(
        err.to_string()
            .starts_with("unexpected trailing data at 0x"),
        "{err}"
    );
}

/// New: the file-reading wrapper propagates the file name, source, mod name.
#[test]
fn parse_plugin_file_reads_and_names() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Wrapper.esp");
    make_plugin(
        &path,
        0,
        &["Fallout4.esm"],
        &[record(
            "ARMO",
            0x0100_0002,
            &subrecord("EDID", b"armo_W\x00"),
            0,
        )],
    );
    let info = parse_plugin_file(&path, PluginSource::Mo2, "Some Mod", None).unwrap();
    assert_eq!(info.name, "Wrapper.esp");
    assert_eq!(info.source, PluginSource::Mo2);
    assert_eq!(info.mod_name, "Some Mod");
    assert_eq!(info.records.len(), 1);
    assert_eq!(info.active, None);
}

/// New: a missing file surfaces as a read error.
#[test]
fn parse_plugin_file_missing_file_errors() {
    let err = parse_plugin_file(
        Path::new("/nonexistent/nope.esp"),
        PluginSource::Folder,
        "",
        None,
    )
    .unwrap_err();
    assert!(matches!(err, PluginReadError::Io(_)));
}

/// New (CP-06): a set cancel token aborts the GRUP walk with `Cancelled`.
#[test]
fn cancel_token_aborts_walk() {
    let data = make_plugin_bytes(
        0,
        &["Fallout4.esm"],
        &[record(
            "ARMO",
            0x0100_0001,
            &subrecord("EDID", b"armo_Cancelled\x00"),
            0,
        )],
    );
    let cancel = std::sync::atomic::AtomicBool::new(true);
    let err = parse_plugin(&data, "C.esp", PluginSource::Folder, "", Some(&cancel)).unwrap_err();
    assert!(matches!(err, PluginParseError::Cancelled));
    // With the flag clear, parsing proceeds normally.
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let info = parse_plugin(&data, "C.esp", PluginSource::Folder, "", Some(&cancel)).unwrap();
    assert_eq!(info.records.len(), 1);
}
