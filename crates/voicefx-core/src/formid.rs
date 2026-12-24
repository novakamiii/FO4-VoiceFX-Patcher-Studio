// SPDX-License-Identifier: GPL-3.0-only

//! FormID plugin-ownership rules and reference resolution.
//!
//! Ports Python `is_plugin_owned` (lines 207–216) and
//! `resolve_plugin_form_reference` (lines 219–229). Python passed
//! `"plugin|FORMID"` strings around; here the reference is a typed value
//! with a single normalization point, [`FormRef::key`].

use crate::constants::ESL_HEADER_FLAG;

/// A resolved form reference: the owning plugin's name plus the plugin-local
/// (24-bit) FormID.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FormRef {
    pub plugin: String,
    pub form_id: u32,
}

impl FormRef {
    /// Resolve an on-disk FormID against a plugin's master list.
    ///
    /// The high byte indexes the masters list; an index equal to the master
    /// count refers to this plugin itself; anything beyond is unresolvable
    /// and yields `None` (Python returned `None` the same way).
    pub fn resolve(raw_form_id: u32, masters: &[String], plugin_name: &str) -> Option<Self> {
        let owner_index = (raw_form_id >> 24) as usize;
        let plugin = if owner_index < masters.len() {
            masters[owner_index].as_str()
        } else if owner_index == masters.len() {
            plugin_name
        } else {
            return None;
        };
        Some(Self {
            plugin: plugin.to_owned(),
            form_id: raw_form_id & 0x00FF_FFFF,
        })
    }

    /// Normalized identity key: lowercase plugin, `|`, uppercase 6-digit hex
    /// FormID. This is the single normalization point replacing the
    /// `casefold()`-ed strings Python used in every map.
    pub fn key(&self) -> String {
        format!("{}|{:06X}", self.plugin.to_lowercase(), self.form_id)
    }

    /// Six-digit uppercase hex of the local FormID, e.g. `"00080B"`.
    pub fn local_id(&self) -> String {
        format!("{:06X}", self.form_id)
    }
}

impl std::fmt::Display for FormRef {
    /// `{plugin}|{FORMID}` with the plugin's original casing, like the
    /// string Python's resolver returned.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}|{:06X}", self.plugin, self.form_id)
    }
}

/// True when the record was created by this plugin rather than being an
/// override of a master record (Python `is_plugin_owned`).
///
/// ESL light-plugin records use a compact 12-bit object ID (0x800–0xFFF);
/// the upper byte of the on-disk FormID still indexes the plugin's master
/// list, and requiring it to equal the master count excludes overridden
/// master records.
pub fn is_plugin_owned(raw_form_id: u32, header_flags: u32, master_count: usize) -> bool {
    let local = raw_form_id & 0x00FF_FFFF;
    if header_flags & ESL_HEADER_FLAG != 0 {
        let owner_index = (raw_form_id >> 24) & 0xFF;
        return owner_index == (master_count & 0xFF) as u32 && (0x800..=0xFFF).contains(&local);
    }
    (raw_form_id >> 24) == (master_count & 0xFF) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_ownership_requires_owner_byte_equal_to_master_count() {
        assert!(is_plugin_owned(0x0101_2345, 0, 1));
        assert!(!is_plugin_owned(0x0001_2345, 0, 1)); // override of a master record
        assert!(!is_plugin_owned(0x0201_2345, 0, 1)); // beyond the plugin itself
    }

    #[test]
    fn esl_ownership_adds_compact_id_range() {
        let esl = ESL_HEADER_FLAG;
        assert!(is_plugin_owned(0x0100_0800, esl, 1)); // lower bound
        assert!(is_plugin_owned(0x0100_0FFF, esl, 1)); // upper bound
        assert!(!is_plugin_owned(0x0100_07FF, esl, 1)); // below range
        assert!(!is_plugin_owned(0x0100_1000, esl, 1)); // above range
        assert!(!is_plugin_owned(0x0000_080B, esl, 1)); // in range, wrong owner byte
    }

    #[test]
    fn resolve_indexes_masters_then_self() {
        let masters = vec!["Fallout4.esm".to_owned()];
        assert_eq!(
            FormRef::resolve(0x0000_08F6, &masters, "Mod.esp"),
            Some(FormRef {
                plugin: "Fallout4.esm".to_owned(),
                form_id: 0x8F6
            })
        );
        assert_eq!(
            FormRef::resolve(0x0100_080B, &masters, "Mod.esp"),
            Some(FormRef {
                plugin: "Mod.esp".to_owned(),
                form_id: 0x80B
            })
        );
        assert_eq!(FormRef::resolve(0x0200_080B, &masters, "Mod.esp"), None);
    }

    #[test]
    fn key_is_lowercase_plugin_and_uppercase_hex_id() {
        let reference = FormRef {
            plugin: "My Mod.ESP".to_owned(),
            form_id: 0x80B,
        };
        assert_eq!(reference.key(), "my mod.esp|00080B");
        assert_eq!(reference.local_id(), "00080B");
        assert_eq!(reference.to_string(), "My Mod.ESP|00080B");
    }
}
