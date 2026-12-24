// SPDX-License-Identifier: GPL-3.0-only

//! Subrecord iteration and record payload decoding.
//!
//! `iter_subrecords` ports Python `iter_subrecords` (lines 77–98).
//! `record_payload` is the unified replacement for the duplicated zlib
//! handling in Python's `decode_record_fields` (lines 101–118) and
//! `decode_subrecords` (lines 232–240).

use std::borrow::Cow;
use std::io::Read;

use flate2::read::ZlibDecoder;
use thiserror::Error;

use crate::constants::COMPRESSED_RECORD_FLAG;

/// Four-byte record or subrecord signature, e.g. `*b"EDID"`.
pub type Sig = [u8; 4];

/// ASCII-safe rendering of a signature for error messages.
pub fn sig_text(sig: &Sig) -> String {
    sig.iter()
        .map(|&b| if b.is_ascii_graphic() { b as char } else { '.' })
        .collect()
}

#[derive(Debug, Error)]
pub enum SubrecordError {
    #[error("truncated XXXX subrecord")]
    TruncatedXxxx,
    #[error("{0} subrecord exceeds record boundary")]
    ExceedsBoundary(String),
    #[error("unexpected trailing bytes in subrecord data")]
    TrailingBytes,
}

/// Iterate the subrecords of a record payload, resolving `XXXX` extended
/// sizes. Leniency rule (as in Python): trailing bytes are tolerated only
/// when all of them are zero.
pub fn iter_subrecords(data: &[u8]) -> Result<Vec<(Sig, &[u8])>, SubrecordError> {
    let mut subrecords = Vec::new();
    let mut pos = 0;
    let mut extended_size: Option<u32> = None;
    while pos + 6 <= data.len() {
        let sig: Sig = data[pos..pos + 4].try_into().unwrap();
        let size = u16::from_le_bytes(data[pos + 4..pos + 6].try_into().unwrap());
        pos += 6;
        if sig == *b"XXXX" {
            if pos + 4 > data.len() {
                return Err(SubrecordError::TruncatedXxxx);
            }
            extended_size = Some(u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()));
            pos += 4;
            continue;
        }
        let payload_size = extended_size.take().unwrap_or(u32::from(size)) as usize;
        let end = pos + payload_size;
        if end > data.len() {
            return Err(SubrecordError::ExceedsBoundary(sig_text(&sig)));
        }
        subrecords.push((sig, &data[pos..end]));
        pos = end;
    }
    if pos != data.len() && data[pos..].iter().any(|&b| b != 0) {
        return Err(SubrecordError::TrailingBytes);
    }
    Ok(subrecords)
}

#[derive(Debug, Error)]
pub enum RecordPayloadError {
    #[error("compressed record has no size prefix")]
    NoSizePrefix,
    #[error("compressed record size mismatch ({actual} != {expected})")]
    SizeMismatch { expected: usize, actual: usize },
    #[error("invalid zlib stream: {0}")]
    Zlib(#[from] std::io::Error),
}

/// Return the record's payload, decompressing it first when the compressed
/// flag is set: a 4-byte little-endian uncompressed-size prefix followed by
/// a zlib stream whose length must match the prefix exactly.
///
/// Callers keep the returned buffer alive and pass it to [`iter_subrecords`]
/// — the same two-step shape as the Python code.
pub fn record_payload(payload: &[u8], flags: u32) -> Result<Cow<'_, [u8]>, RecordPayloadError> {
    if flags & COMPRESSED_RECORD_FLAG == 0 {
        return Ok(Cow::Borrowed(payload));
    }
    if payload.len() < 4 {
        return Err(RecordPayloadError::NoSizePrefix);
    }
    let expected = u32::from_le_bytes(payload[..4].try_into().unwrap()) as usize;
    let mut out = Vec::with_capacity(expected);
    ZlibDecoder::new(&payload[4..]).read_to_end(&mut out)?;
    if out.len() != expected {
        return Err(RecordPayloadError::SizeMismatch {
            expected,
            actual: out.len(),
        });
    }
    Ok(Cow::Owned(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixture-style subrecord builder (mirrors tests/common, which src unit
    /// tests cannot import).
    fn sub(sig: &str, payload: &[u8]) -> Vec<u8> {
        let mut out = sig.as_bytes().to_vec();
        out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    fn concat(parts: &[&[u8]]) -> Vec<u8> {
        parts.concat()
    }

    fn zlib_compress(data: &[u8]) -> Vec<u8> {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;
        use std::io::Write;
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn iterates_basic_subrecords() {
        let data = concat(&[&sub("EDID", b"abc"), &sub("FULL", b"def")]);
        let subs = iter_subrecords(&data).unwrap();
        assert_eq!(subs.len(), 2);
        assert_eq!(subs[0], (*b"EDID", &b"abc"[..]));
        assert_eq!(subs[1], (*b"FULL", &b"def"[..]));
    }

    #[test]
    fn empty_subrecord_is_allowed() {
        let data = sub("DATA", b"");
        let subs = iter_subrecords(&data).unwrap();
        assert_eq!(subs.len(), 1);
        assert!(subs[0].1.is_empty());
    }

    #[test]
    fn xxxx_extends_next_payload_size() {
        let mut data = sub("XXXX", &4u32.to_le_bytes());
        // The next subrecord's u16 size is ignored after an XXXX.
        data.extend_from_slice(b"DATA");
        data.extend_from_slice(&0u16.to_le_bytes());
        data.extend_from_slice(b"wxyz");
        let subs = iter_subrecords(&data).unwrap();
        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0].0, *b"DATA");
        assert_eq!(subs[0].1, b"wxyz");
    }

    #[test]
    fn truncated_xxxx_is_an_error() {
        let mut data = b"XXXX".to_vec();
        data.extend_from_slice(&4u16.to_le_bytes());
        data.extend_from_slice(&[0xAB, 0xCD]);
        assert!(matches!(
            iter_subrecords(&data),
            Err(SubrecordError::TruncatedXxxx)
        ));
    }

    #[test]
    fn payload_crossing_boundary_is_an_error() {
        let mut data = b"EDID".to_vec();
        data.extend_from_slice(&10u16.to_le_bytes());
        data.extend_from_slice(b"abc");
        assert!(matches!(
            iter_subrecords(&data),
            Err(SubrecordError::ExceedsBoundary(sig)) if sig == "EDID"
        ));
    }

    #[test]
    fn all_zero_trailing_bytes_are_tolerated() {
        let mut data = sub("EDID", b"abc");
        data.extend_from_slice(&[0, 0]);
        assert_eq!(iter_subrecords(&data).unwrap().len(), 1);
    }

    #[test]
    fn nonzero_trailing_bytes_are_rejected() {
        let mut data = sub("EDID", b"abc");
        data.extend_from_slice(&[0, 1]);
        assert!(matches!(
            iter_subrecords(&data),
            Err(SubrecordError::TrailingBytes)
        ));
    }

    #[test]
    fn uncompressed_payload_is_borrowed_unchanged() {
        let payload = b"EDID\x03abc".as_slice();
        match record_payload(payload, 0).unwrap() {
            Cow::Borrowed(data) => assert_eq!(data, payload),
            Cow::Owned(_) => panic!("uncompressed payload must stay borrowed"),
        }
    }

    #[test]
    fn compressed_payload_round_trips() {
        let original = b"EDID\x0aarmo_Test\x00".to_vec();
        let mut prefixed = (original.len() as u32).to_le_bytes().to_vec();
        prefixed.extend_from_slice(&zlib_compress(&original));
        match record_payload(&prefixed, COMPRESSED_RECORD_FLAG).unwrap() {
            Cow::Owned(data) => assert_eq!(data, original),
            Cow::Borrowed(_) => panic!("compressed payload must be owned"),
        }
    }

    #[test]
    fn compressed_size_mismatch_is_an_error() {
        let mut prefixed = 9u32.to_le_bytes().to_vec();
        prefixed.extend_from_slice(&zlib_compress(b"hello"));
        assert!(matches!(
            record_payload(&prefixed, COMPRESSED_RECORD_FLAG),
            Err(RecordPayloadError::SizeMismatch {
                expected: 9,
                actual: 5
            })
        ));
    }

    #[test]
    fn compressed_payload_without_size_prefix_is_an_error() {
        assert!(matches!(
            record_payload(&[0x01, 0x02], COMPRESSED_RECORD_FLAG),
            Err(RecordPayloadError::NoSizePrefix)
        ));
    }

    #[test]
    fn compressed_flag_clear_skips_decompression() {
        // A payload that merely looks like a size prefix stays untouched.
        let payload = [0x05, 0x00, 0x00, 0x00, 0xAA];
        assert_eq!(record_payload(&payload, 0).unwrap().as_ref(), &payload);
    }
}
