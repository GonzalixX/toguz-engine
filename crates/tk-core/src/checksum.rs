//! CRC-32 checksum, shared by every on-disk format in the workspace.
//!
//! Standard CRC-32 (IEEE 802.3, polynomial `0xEDB88320`, reflected), the same
//! checksum used by `zip`/`gzip`. Implemented directly with a precomputed
//! 256-entry table: nothing already in the workspace's dependency tree
//! exposes a CRC-32 (checked `Cargo.lock` before writing this), and the
//! algorithm is short enough to own (CLAUDE.md: no new dependency without
//! checking first).
//!
//! This used to be copied byte for byte into `tk-book`, `tk-nnue`,
//! `tk-tablebase` and `bins/tk-selfplay`, each with its own
//! `crc32_matches_known_vectors` test; it now lives here once and those four
//! call [`crc32`] instead.

/// The CRC-32 lookup table, built once and cached.
fn table() -> &'static [u32; 256] {
    use std::sync::OnceLock;
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        let mut i = 0usize;
        while i < 256 {
            let mut crc = i as u32;
            let mut bit = 0;
            while bit < 8 {
                crc = if crc & 1 != 0 {
                    0xEDB8_8320 ^ (crc >> 1)
                } else {
                    crc >> 1
                };
                bit += 1;
            }
            table[i] = crc;
            i += 1;
        }
        table
    })
}

/// Standard CRC-32 (IEEE 802.3, reflected) of `bytes`.
#[must_use]
pub fn crc32(bytes: &[u8]) -> u32 {
    let table = table();
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        let idx = ((crc ^ u32::from(byte)) & 0xFF) as usize;
        crc = table[idx] ^ (crc >> 8);
    }
    !crc
}

/// Incremental CRC-32 state, for callers that need to feed the checksum in
/// chunks rather than hold the whole body in memory at once (e.g.
/// `bins/tk-selfplay`'s dataset writer/reader). [`crc32`] is exactly
/// `Crc32::new()` plus one [`Crc32::update`] plus [`Crc32::finish`].
#[derive(Debug, Clone, Copy)]
pub struct Crc32 {
    state: u32,
}

impl Crc32 {
    /// Starts a fresh CRC-32 computation.
    #[must_use]
    pub fn new() -> Self {
        Crc32 { state: 0xFFFF_FFFF }
    }

    /// Feeds another chunk of bytes into the running checksum.
    pub fn update(&mut self, data: &[u8]) {
        let table = table();
        for &byte in data {
            let idx = ((self.state ^ u32::from(byte)) & 0xFF) as usize;
            self.state = table[idx] ^ (self.state >> 8);
        }
    }

    /// Finishes the computation and returns the checksum.
    #[must_use]
    pub fn finish(self) -> u32 {
        !self.state
    }
}

impl Default for Crc32 {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_known_vectors() {
        // Standard CRC-32 (IEEE 802.3) test vectors.
        assert_eq!(crc32(b""), 0x0000_0000);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn incremental_matches_one_shot() {
        let mut crc = Crc32::new();
        crc.update(b"1234");
        crc.update(b"56789");
        assert_eq!(crc.finish(), crc32(b"123456789"));
    }
}
