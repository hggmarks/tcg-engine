//! The Content Hash of a ruleset or catalog file (ADR-0054).
//!
//! The engine never computes one: the loader hashes the exact text it is given and fills the
//! draft's field, and the engine stores and compares the opaque 32 bytes.

use std::fmt;

/// The SHA-256 of the exact text of a ruleset or catalog file (ADR-0054). Opaque to the engine.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ContentHash([u8; 32]);

impl ContentHash {
    /// The Content Hash with these 32 bytes.
    pub const fn from_bytes(bytes: [u8; 32]) -> ContentHash {
        ContentHash(bytes)
    }

    /// The 32 bytes of the hash.
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// 64 lowercase hexadecimal digits.
impl fmt::Display for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in &self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

/// `ContentHash(` and the 64 lowercase hexadecimal digits.
impl fmt::Debug for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ContentHash({self})")
    }
}

#[cfg(test)]
mod tests {
    use super::ContentHash;

    #[test]
    fn a_content_hash_displays_as_64_lowercase_hex_digits() {
        let mut bytes = [0u8; 32];
        bytes[0] = 0xab;
        bytes[31] = 0x07;
        let hash = ContentHash::from_bytes(bytes);
        let shown = hash.to_string();
        assert_eq!(shown.len(), 64);
        assert!(shown.starts_with("ab00"));
        assert!(shown.ends_with("0007"));
        assert_eq!(format!("{hash:?}"), format!("ContentHash({shown})"));
        assert_eq!(hash.as_bytes(), &bytes);
    }
}
