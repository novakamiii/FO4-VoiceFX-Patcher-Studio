// SPDX-License-Identifier: GPL-3.0-only

//! Sanity checks for the synthetic fixture builders against the real header
//! parser, so later checkpoints can trust the fixtures.

mod common;

use common::{make_plugin, make_plugin_bytes, record, subrecord};
use voicefx_core::constants::ESL_HEADER_FLAG;
use voicefx_core::plugin::parse_plugin_header;

#[test]
fn fixture_plugin_header_round_trips() {
    let data = make_plugin_bytes(
        0x0000_0200,
        &["Fallout4.esm", "Other.esm"],
        &[record(
            "ARMO",
            0x0100_080B,
            &subrecord("EDID", b"armo_Test\x00"),
            0,
        )],
    );
    let header = parse_plugin_header(&data).expect("fixture plugin should parse");
    assert_eq!(header.flags, 0x0000_0200);
    assert_eq!(
        header.masters,
        ["Fallout4.esm".to_owned(), "Other.esm".to_owned()]
    );
    // Record groups begin immediately after the TES4 record.
    assert_eq!(
        &data[header.records_start..header.records_start + 4],
        b"GRUP"
    );
}

#[test]
fn make_plugin_writes_parseable_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Example.esl");
    make_plugin(
        &path,
        ESL_HEADER_FLAG,
        &["Fallout4.esm"],
        &[record(
            "ARMO",
            0x0100_080B,
            &subrecord("EDID", b"armo_Test\x00"),
            0,
        )],
    );
    let header = parse_plugin_header(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(header.masters, ["Fallout4.esm".to_owned()]);
    assert_eq!(header.flags & ESL_HEADER_FLAG, ESL_HEADER_FLAG);
}
