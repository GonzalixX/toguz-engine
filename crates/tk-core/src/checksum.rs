//! CRC-32 and SHA-256 checksums, shared by every on-disk format and file
//! provenance record in the workspace.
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
//!
//! [`sha256`] (plus [`to_hex`] to render it) is a second, unrelated
//! checksum, added for roadmap 1.10: it identifies a *file* for provenance
//! (a network's weights, an opening-suite text file) in a report or a
//! header comment, rather than checking an on-disk format's own integrity,
//! which stays CRC-32. Implemented directly for the same reason as CRC-32
//! (checked `Cargo.lock` first — nothing already exposes SHA-256).
//! `tk-arena-cli match --openings` and `tk-tools opening-suite generate`
//! (`data/openings/README.md`) are its first two callers.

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

// ---------------------------------------------------------------- SHA-256

/// The 64 round constants of SHA-256 (FIPS 180-4 §4.2.2), the first 32 bits
/// of the fractional parts of the cube roots of the first 64 primes.
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256's initial hash value (FIPS 180-4 §5.3.3), the first 32 bits of the
/// fractional parts of the square roots of the first 8 primes.
const H0: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// SHA-256 (FIPS 180-4) of `bytes`, used to record the provenance of a
/// network or opening-suite file in a report/header rather than to check
/// on-disk format integrity (that stays CRC-32, see [`crc32`]).
///
/// Implemented directly, like [`crc32`], since nothing already in the
/// workspace's dependency tree exposes SHA-256 (checked `Cargo.lock` before
/// writing this) and the algorithm is short enough to own.
#[must_use]
pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut h = H0;

    let bit_len = (bytes.len() as u64) * 8;
    let mut padded = bytes.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Renders `bytes` (typically a [`sha256`] digest) as lowercase hex, the
/// convention every report/header in this workspace uses for a checksum.
#[must_use]
pub fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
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

    #[test]
    fn sha256_matches_known_vectors() {
        // FIPS 180-4 / NIST test vectors.
        assert_eq!(
            to_hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            to_hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha256_matches_the_448_bit_vector() {
        // FIPS 180-4 §Appendix B / NIST: 56 bytes, one message block plus one
        // padding-only block -- the boundary where a single 64-byte block no
        // longer has room for the `0x80` byte and the 8-byte length.
        let message = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(message.len(), 56);
        assert_eq!(
            to_hex(&sha256(message)),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn sha256_matches_the_896_bit_vector() {
        // FIPS 180-4 §Appendix B / NIST: 112 bytes, spanning two full
        // message blocks before the padding-only block.
        let message = b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu";
        assert_eq!(message.len(), 112);
        assert_eq!(
            to_hex(&sha256(message)),
            "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1"
        );
    }

    #[test]
    fn sha256_matches_one_million_repeated_a() {
        // FIPS 180-4 §Appendix B / NIST: a message far larger than one
        // block, checking the multi-block loop rather than just its edges.
        let message = vec![b'a'; 1_000_000];
        assert_eq!(
            to_hex(&sha256(&message)),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn sha256_matches_a_55_byte_message() {
        // 55 bytes is the other side of the same boundary as the 448-bit
        // vector above: the largest message that still fits, padding and
        // all, in a single 64-byte block.
        let message = vec![b'a'; 55];
        assert_eq!(
            to_hex(&sha256(&message)),
            "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318"
        );
    }
}
