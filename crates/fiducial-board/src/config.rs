//! The config region: what `fid provision` writes and a node reads at boot.
//!
//! A region is a small, self-checking record of named values. Which names it
//! holds is derived from the node's interfaces and buses by `fid provision`; the
//! layout here is the one thing both sides share, so neither writes it by hand.
//!
//! ```text
//! [ "FDCF"(4) | VERSION(1) | LEN(2, LE) | ENTRIES(LEN) | CRC32(4, LE) ]
//! entry = [ KEY_LEN(1) | KEY | VALUE_LEN(2, LE) | VALUE ]
//! ```
//!
//! `CRC32` covers everything before it, with the same CRC the protocol uses.
//! Flash that was never written reads as `0xFF`, which is not the magic, so an
//! unprovisioned node is [`ConfigError::Blank`] rather than garbage.

use fiducial_protocol::crc32;

/// The first four bytes of a written region.
pub const MAGIC: [u8; 4] = *b"FDCF";
/// The layout version this crate writes and reads.
pub const VERSION: u8 = 1;
const HEADER: usize = 7;
const TRAILER: usize = 4;

/// The device id, 8 bytes.
pub const KEY_DEVICE: &str = "device";
/// The product's slug.
pub const KEY_PRODUCT: &str = "product";
/// The deployment this node belongs to.
pub const KEY_DEPLOYMENT: &str = "deployment";
/// The key of the node's id in the topology, the name its topics carry.
pub const KEY_NODE: &str = "node";

/// Why a region could not be written or read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    /// Nothing was ever written (erased flash, or not the magic).
    Blank,
    /// Written by a layout version this crate does not know.
    Version(u8),
    /// The record is shorter than it says, or an entry runs past its end.
    Truncated,
    /// The checksum does not match: the region is damaged.
    Checksum,
    /// The buffer is too small, or a key or value is too long.
    TooLarge,
}

/// Write `entries` into `out`. Returns the number of bytes written.
///
/// A key is at most 255 bytes and a value at most 65535.
pub fn encode(entries: &[(&str, &[u8])], out: &mut [u8]) -> Result<usize, ConfigError> {
    let mut len = 0usize;
    for (k, v) in entries {
        if k.is_empty() || k.len() > 255 || v.len() > u16::MAX as usize {
            return Err(ConfigError::TooLarge);
        }
        len += 1 + k.len() + 2 + v.len();
    }
    if len > u16::MAX as usize || out.len() < HEADER + len + TRAILER {
        return Err(ConfigError::TooLarge);
    }
    out[..4].copy_from_slice(&MAGIC);
    out[4] = VERSION;
    out[5..7].copy_from_slice(&(len as u16).to_le_bytes());
    let mut at = HEADER;
    for (k, v) in entries {
        out[at] = k.len() as u8;
        out[at + 1..at + 1 + k.len()].copy_from_slice(k.as_bytes());
        at += 1 + k.len();
        out[at..at + 2].copy_from_slice(&(v.len() as u16).to_le_bytes());
        out[at + 2..at + 2 + v.len()].copy_from_slice(v);
        at += 2 + v.len();
    }
    let crc = crc32(&out[..at]);
    out[at..at + TRAILER].copy_from_slice(&crc.to_le_bytes());
    Ok(at + TRAILER)
}

/// A region that has been read and checked. Values borrow the bytes read.
#[derive(Debug, Clone, Copy)]
pub struct Config<'a> {
    entries: &'a [u8],
}

impl<'a> Config<'a> {
    /// Check `bytes` (the region as read from flash, possibly longer than the
    /// record) and open it.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, ConfigError> {
        if bytes.len() < 4 || bytes[..4] != MAGIC {
            return Err(ConfigError::Blank);
        }
        if bytes.len() < HEADER {
            return Err(ConfigError::Truncated);
        }
        if bytes[4] != VERSION {
            return Err(ConfigError::Version(bytes[4]));
        }
        let len = u16::from_le_bytes([bytes[5], bytes[6]]) as usize;
        let end = HEADER + len;
        if bytes.len() < end + TRAILER {
            return Err(ConfigError::Truncated);
        }
        let want = u32::from_le_bytes([bytes[end], bytes[end + 1], bytes[end + 2], bytes[end + 3]]);
        if crc32(&bytes[..end]) != want {
            return Err(ConfigError::Checksum);
        }
        let c = Config {
            entries: &bytes[HEADER..end],
        };
        // Every entry must sit inside the record, so `get` and `iter` cannot fail.
        let mut it = c.iter_raw();
        while it.next_entry()?.is_some() {}
        Ok(c)
    }

    /// The value stored under `key`.
    pub fn get(&self, key: &str) -> Option<&'a [u8]> {
        self.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }

    /// The value under `key` as text.
    pub fn text(&self, key: &str) -> Option<&'a str> {
        self.get(key).and_then(|v| core::str::from_utf8(v).ok())
    }

    /// Every entry, in the order written.
    pub fn iter(&self) -> impl Iterator<Item = (&'a str, &'a [u8])> {
        let mut it = self.iter_raw();
        core::iter::from_fn(move || it.next_entry().ok().flatten())
    }

    fn iter_raw(&self) -> Entries<'a> {
        Entries { rest: self.entries }
    }
}

struct Entries<'a> {
    rest: &'a [u8],
}

impl<'a> Entries<'a> {
    fn next_entry(&mut self) -> Result<Option<(&'a str, &'a [u8])>, ConfigError> {
        if self.rest.is_empty() {
            return Ok(None);
        }
        let kl = self.rest[0] as usize;
        let after_key = 1 + kl;
        if kl == 0 || self.rest.len() < after_key + 2 {
            return Err(ConfigError::Truncated);
        }
        let key =
            core::str::from_utf8(&self.rest[1..after_key]).map_err(|_| ConfigError::Truncated)?;
        let vl = u16::from_le_bytes([self.rest[after_key], self.rest[after_key + 1]]) as usize;
        let end = after_key + 2 + vl;
        if self.rest.len() < end {
            return Err(ConfigError::Truncated);
        }
        let v = &self.rest[after_key + 2..end];
        self.rest = &self.rest[end..];
        Ok(Some((key, v)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(entries: &[(&str, &[u8])]) -> ([u8; 256], usize) {
        let mut b = [0xFFu8; 256];
        let n = encode(entries, &mut b).unwrap();
        (b, n)
    }

    #[test]
    fn what_is_written_is_read_back_by_name() {
        let (b, n) = region(&[
            (KEY_PRODUCT, b"noark"),
            ("wifi.ssid", b"skola"),
            ("empty", b""),
        ]);
        // The region is read from a flash page longer than the record.
        let c = Config::parse(&b).unwrap();
        assert_eq!(c.text(KEY_PRODUCT), Some("noark"));
        assert_eq!(c.get("wifi.ssid"), Some(&b"skola"[..]));
        assert_eq!(c.get("empty"), Some(&b""[..]));
        assert_eq!(c.get("nope"), None);
        assert_eq!(c.iter().count(), 3);
        assert!(n < 256);
    }

    #[test]
    fn erased_flash_is_blank_not_garbage() {
        assert_eq!(Config::parse(&[0xFF; 64]).unwrap_err(), ConfigError::Blank);
        assert_eq!(Config::parse(&[]).unwrap_err(), ConfigError::Blank);
    }

    #[test]
    fn a_flipped_bit_is_a_checksum_error() {
        let (mut b, _) = region(&[("k", b"value")]);
        b[HEADER + 5] ^= 1;
        assert_eq!(Config::parse(&b).unwrap_err(), ConfigError::Checksum);
    }

    #[test]
    fn a_cut_record_and_another_version_are_named() {
        let (b, n) = region(&[("k", b"value")]);
        assert_eq!(
            Config::parse(&b[..n - 1]).unwrap_err(),
            ConfigError::Truncated
        );
        let (mut b, _) = region(&[("k", b"value")]);
        b[4] = 9;
        assert_eq!(Config::parse(&b).unwrap_err(), ConfigError::Version(9));
    }

    #[test]
    fn too_small_a_buffer_or_an_empty_key_is_refused() {
        let mut b = [0u8; 8];
        assert_eq!(
            encode(&[("k", b"value")], &mut b),
            Err(ConfigError::TooLarge)
        );
        let mut b = [0u8; 64];
        assert_eq!(encode(&[("", b"v")], &mut b), Err(ConfigError::TooLarge));
    }
}
