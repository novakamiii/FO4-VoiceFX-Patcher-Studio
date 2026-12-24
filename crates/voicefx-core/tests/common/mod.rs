// SPDX-License-Identifier: GPL-3.0-only

//! Synthetic plugin builders — Rust ports of the `subrecord`, `record`, and
//! `make_plugin` helpers from the Python test suite (`test_core.py`,
//! lines 16–30). Shared by the integration tests of this crate.

use std::path::Path;

use voicefx_core::constants::{GROUP_HEADER_SIZE, RECORD_HEADER_SIZE};

/// One subrecord: 4-byte ASCII signature, u16 LE payload size, payload.
pub fn subrecord(sig: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + payload.len());
    out.extend_from_slice(sig.as_bytes());
    out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// One record: 4-byte signature + 24-byte header (payload size, flags,
/// form id, and the same constant trailing fields as the Python fixtures)
/// + payload.
pub fn record(sig: &str, form_id: u32, payload: &[u8], flags: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(RECORD_HEADER_SIZE + payload.len());
    out.extend_from_slice(sig.as_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&form_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&44u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// A minimal plugin as bytes: a TES4 header record with MAST subrecords,
/// then one top-level GRUP containing `records`.
pub fn make_plugin_bytes(flags: u32, masters: &[&str], records: &[Vec<u8>]) -> Vec<u8> {
    let mut header_payload = Vec::new();
    for name in masters {
        let mut mast = name.as_bytes().to_vec();
        mast.push(0);
        header_payload.extend(subrecord("MAST", &mast));
    }
    let tes4 = record("TES4", 0, &header_payload, flags);

    let grouped_len: usize = records.iter().map(Vec::len).sum();
    let mut group = Vec::with_capacity(GROUP_HEADER_SIZE + grouped_len);
    group.extend_from_slice(b"GRUP");
    group.extend_from_slice(&((GROUP_HEADER_SIZE + grouped_len) as u32).to_le_bytes());
    group.extend_from_slice(b"ARMO");
    group.extend_from_slice(&0u32.to_le_bytes());
    group.extend_from_slice(&0u32.to_le_bytes());
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&0u16.to_le_bytes());
    for rec in records {
        group.extend_from_slice(rec);
    }

    let mut out = tes4;
    out.extend_from_slice(&group);
    out
}

/// Write a synthetic plugin to `path` (Python `make_plugin`; the caller
/// creates parent directories, exactly like the Python tests).
#[allow(dead_code)]
pub fn make_plugin(path: &Path, flags: u32, masters: &[&str], records: &[Vec<u8>]) {
    std::fs::write(path, make_plugin_bytes(flags, masters, records))
        .expect("failed to write fixture plugin");
}

/// Concatenate fixture byte pieces.
// Each integration test binary compiles this module independently, so helpers
// used by only some of them trip dead_code elsewhere.
#[allow(dead_code)]
pub fn concat(parts: &[Vec<u8>]) -> Vec<u8> {
    parts.concat()
}

/// zlib-compress bytes for compressed-record fixtures.
#[allow(dead_code)]
pub fn zlib_compress(data: &[u8]) -> Vec<u8> {
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).expect("zlib compress failed");
    encoder.finish().expect("zlib finish failed")
}
