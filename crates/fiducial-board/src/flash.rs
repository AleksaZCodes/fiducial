//! [`Storage`] over a range of NOR flash, for a board whose program keeps its
//! thresholds and schedule across power loss.
//!
//! The medium is `sequential-storage`'s map: items are appended, a page is erased
//! only when the map wraps, and a write interrupted by power loss leaves the older
//! value readable. A board gives this the flash it owns and the range its target row
//! reserves; the program only sees [`Storage`].
//!
//! `sequential-storage` is async and [`Storage`] is not, because a program decides
//! what to store between two awaits and a flash write is not a place to yield. The
//! flash a board hands over is blocking ([`Blocking`]), so each call completes at
//! its first poll and [`block_on`] never waits.

use core::ops::Range;

use embassy_futures::block_on;
use embedded_storage::nor_flash as blocking;
use embedded_storage_async::nor_flash::{ErrorType, NorFlash, ReadNorFlash};
use sequential_storage::cache::{Cache, Uncached};
use sequential_storage::map::{MapConfig, MapStorage};
use sequential_storage::Error;

use crate::{Storage, StorageError};

/// A chip's blocking flash as the async flash the map wants: every call completes
/// at its first poll.
pub struct Blocking<F>(pub F);

impl<F: blocking::ErrorType> ErrorType for Blocking<F> {
    type Error = F::Error;
}

impl<F: blocking::ReadNorFlash> ReadNorFlash for Blocking<F> {
    const READ_SIZE: usize = F::READ_SIZE;
    async fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), Self::Error> {
        self.0.read(offset, bytes)
    }
    fn capacity(&self) -> usize {
        self.0.capacity()
    }
}

impl<F: blocking::NorFlash> NorFlash for Blocking<F> {
    const WRITE_SIZE: usize = F::WRITE_SIZE;
    const ERASE_SIZE: usize = F::ERASE_SIZE;
    async fn erase(&mut self, from: u32, to: u32) -> Result<(), Self::Error> {
        self.0.erase(from, to)
    }
    async fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), Self::Error> {
        self.0.write(offset, bytes)
    }
}

/// The most a stored item may take: the name, a length byte and the value.
pub const ITEM_MAX: usize = 256;
/// The longest key name.
pub const KEY_MAX: usize = 32;

type Hash = [u8; 8];

/// A key-value store in `range` of `flash`.
pub struct FlashKv<F: NorFlash> {
    map: MapStorage<Hash, F, Cache<Uncached, Uncached, Uncached, Hash>>,
    buf: [u8; ITEM_MAX + 32],
}

impl<F: NorFlash> FlashKv<F> {
    /// The map in `range`, which must lie on erase-sector boundaries and span at
    /// least two sectors. `None` when it does not.
    pub fn new(flash: F, range: Range<u32>) -> Option<Self> {
        let config = MapConfig::<F>::try_new(range).ok()?;
        Some(Self {
            map: MapStorage::new(flash, config, Cache::new_uncached()),
            buf: [0; ITEM_MAX + 32],
        })
    }
}

/// A fixed-size name for a key: FNV-1a over its bytes. The stored item carries the
/// key itself, so a collision is detected and refused, never read as another key.
fn hash(key: &str) -> Hash {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h.to_le_bytes()
}

fn failed<E>(e: Error<E>) -> StorageError {
    match e {
        Error::FullStorage | Error::BufferTooBig | Error::BufferTooSmall(_) => StorageError::NoRoom,
        _ => StorageError::Medium,
    }
}

/// The value of an item laid out as `[key length][key][value]`, when its key is `key`.
fn value_of<'a>(item: &'a [u8], key: &str) -> Option<&'a [u8]> {
    let (&n, rest) = item.split_first()?;
    let n = usize::from(n);
    (rest.get(..n)? == key.as_bytes()).then(|| &rest[n..])
}

impl<F: NorFlash> Storage for FlashKv<F> {
    fn write(&mut self, key: &str, value: &[u8]) -> Result<(), StorageError> {
        if key.len() > KEY_MAX || 1 + key.len() + value.len() > ITEM_MAX {
            return Err(StorageError::NoRoom);
        }
        let name = hash(key);
        // A different key with the same hash is refused: replacing it would lose it.
        let existing =
            block_on(self.map.fetch_item::<&[u8]>(&mut self.buf, &name)).map_err(failed)?;
        if let Some(item) = existing {
            if value_of(item, key).is_none() {
                return Err(StorageError::NoRoom);
            }
        }
        let mut item = [0u8; ITEM_MAX];
        item[0] = key.len() as u8;
        item[1..=key.len()].copy_from_slice(key.as_bytes());
        let end = 1 + key.len() + value.len();
        item[1 + key.len()..end].copy_from_slice(value);
        block_on(self.map.store_item(&mut self.buf, &name, &&item[..end])).map_err(failed)
    }

    fn read(&mut self, key: &str, buf: &mut [u8]) -> Result<Option<usize>, StorageError> {
        let name = hash(key);
        let item = block_on(self.map.fetch_item::<&[u8]>(&mut self.buf, &name)).map_err(failed)?;
        let Some(value) = item.and_then(|i| value_of(i, key)) else {
            return Ok(None);
        };
        let out = buf.get_mut(..value.len()).ok_or(StorageError::NoRoom)?;
        out.copy_from_slice(value);
        Ok(Some(value.len()))
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use embedded_storage_async::nor_flash::{
        ErrorType, NorFlashError, NorFlashErrorKind, ReadNorFlash,
    };

    /// 8 sectors of 4 KiB in RAM, erased to 0xFF, written word by word like a chip.
    struct Ram(std::vec::Vec<u8>);

    #[derive(Debug)]
    struct E;
    impl NorFlashError for E {
        fn kind(&self) -> NorFlashErrorKind {
            NorFlashErrorKind::Other
        }
    }
    impl ErrorType for Ram {
        type Error = E;
    }
    impl ReadNorFlash for Ram {
        const READ_SIZE: usize = 1;
        async fn read(&mut self, o: u32, b: &mut [u8]) -> Result<(), E> {
            b.copy_from_slice(&self.0[o as usize..o as usize + b.len()]);
            Ok(())
        }
        fn capacity(&self) -> usize {
            self.0.len()
        }
    }
    impl NorFlash for Ram {
        const WRITE_SIZE: usize = 4;
        const ERASE_SIZE: usize = 4096;
        async fn erase(&mut self, from: u32, to: u32) -> Result<(), E> {
            self.0[from as usize..to as usize].fill(0xFF);
            Ok(())
        }
        async fn write(&mut self, o: u32, b: &[u8]) -> Result<(), E> {
            for (i, x) in b.iter().enumerate() {
                // A NOR write can only clear bits.
                self.0[o as usize + i] &= x;
            }
            Ok(())
        }
    }

    fn kv() -> FlashKv<Ram> {
        FlashKv::new(Ram(std::vec![0xFF; 8 * 4096]), 0..8 * 4096).unwrap()
    }

    #[test]
    fn a_written_value_reads_back_and_a_missing_one_is_none() {
        let mut s = kv();
        let mut b = [0u8; 16];
        assert_eq!(s.read("thr", &mut b), Ok(None));
        s.write("thr", &[1, 2, 3]).unwrap();
        assert_eq!(s.read("thr", &mut b), Ok(Some(3)));
        assert_eq!(&b[..3], &[1, 2, 3]);
    }

    #[test]
    fn a_later_write_replaces_an_earlier_one_across_many_wraps() {
        let mut s = kv();
        let mut b = [0u8; 8];
        for i in 0..2000u32 {
            s.write("n", &i.to_le_bytes()).unwrap();
        }
        assert_eq!(s.read("n", &mut b), Ok(Some(4)));
        assert_eq!(u32::from_le_bytes(b[..4].try_into().unwrap()), 1999);
    }

    #[test]
    fn keys_are_independent() {
        let mut s = kv();
        s.write("a", &[1]).unwrap();
        s.write("b", &[2]).unwrap();
        let mut b = [0u8; 4];
        assert_eq!(s.read("a", &mut b), Ok(Some(1)));
        assert_eq!(b[0], 1);
        assert_eq!(s.read("b", &mut b), Ok(Some(1)));
        assert_eq!(b[0], 2);
    }

    #[test]
    fn a_value_that_does_not_fit_is_no_room_not_a_truncation() {
        let mut s = kv();
        assert_eq!(s.write("big", &[0u8; ITEM_MAX]), Err(StorageError::NoRoom));
        s.write("k", &[9; 10]).unwrap();
        let mut b = [0u8; 4];
        assert_eq!(s.read("k", &mut b), Err(StorageError::NoRoom));
    }

    #[test]
    fn the_flash_survives_a_restart() {
        let mut s = kv();
        s.write("keep", b"yes").unwrap();
        let ram = {
            let FlashKv { map, .. } = s;
            map.destroy().0
        };
        let mut s = FlashKv::new(ram, 0..8 * 4096).unwrap();
        let mut b = [0u8; 4];
        assert_eq!(s.read("keep", &mut b), Ok(Some(3)));
    }
}
