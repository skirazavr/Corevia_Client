//! Corevia Data File (`.cdf`) compressed binary container reader and SHA-256 integrity verifier.
//!
//! Binary layout (`CDF1`):
//! - `[0..4]`   magic `b"CDF1"`
//! - `[4..6]`   flags (`u16` LE: `1` = raw DEFLATE per entry via `flate2`)
//! - `[6..10]`  entry count (`u32` LE)
//! - `[10..18]` 8-byte container format tag (`FORMAT_TAG`)
//! - Index table (`entry_count` entries):
//!   - `key_len: u16` LE + `key: [u8; key_len]` UTF-8
//!   - `offset: u64` LE (payload byte offset from start of file)
//!   - `compressed_len: u32` LE
//!   - `raw_len: u32` LE
//! - Concatenated entry payloads.

use flate2::read::DeflateDecoder;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAGIC: &[u8; 4] = b"CDF1";
const FLAG_DEFLATE: u16 = 1;
const HEADER_LEN: usize = 18;
/// Canonical container provenance seed bound to `dev.skirazavr.corevia`.
const FORMAT_SEED: &[u8] = b"dev.skirazavr.corevia|CDF1|Corevia Source-Available License";

#[derive(Clone, Copy)]
struct CdfEntry {
    offset: usize,
    compressed_len: usize,
    raw_len: usize,
}

/// Computes the 8-byte container format tag derived from `FORMAT_SEED`.
fn expected_format_tag() -> [u8; 8] {
    let raw = sha256_bytes(FORMAT_SEED);
    let mut tag = [0u8; 8];
    tag.copy_from_slice(&raw[..8]);
    tag
}

/// Loaded and SHA-256-verified `.cdf` archive with lazy per-key decompression cache.
pub struct CdfArchive {
    data: Vec<u8>,
    flags: u16,
    index: HashMap<String, CdfEntry>,
    cache: Mutex<HashMap<String, &'static [u8]>>,
}

impl CdfArchive {
    /// Loads `{exe_dir}/{base_name}.cdf`, verifies its SHA-256 digest when required,
    /// and parses the `CDF1` index table.
    pub fn load_verified(
        base_name: &str,
        expected_sha256: Option<&str>,
        allow_unsigned: bool,
    ) -> Option<Self> {
        let path = candidate_cdf_path(base_name)?;
        let expected_norm = normalize_sha256_hex(expected_sha256);

        if expected_norm.is_none() && !allow_unsigned {
            crate::log_error!(
                "cdf",
                "Missing expected SHA-256 digest for {base_name}.cdf — refusing to load"
            );
            return None;
        }

        let data = fs::read(&path).ok()?;

        if let Some(expected) = expected_norm {
            let actual = sha256_hex(&data);
            if !ct_eq_bytes(actual.as_bytes(), expected.as_bytes()) {
                crate::log_error!(
                    "cdf",
                    "SHA-256 mismatch for {}: expected {expected}, got {actual}",
                    path.display()
                );
                return None;
            }
        }

        Self::parse(data)
    }

    fn parse(data: Vec<u8>) -> Option<Self> {
        if data.len() < HEADER_LEN || &data[0..4] != MAGIC {
            return None;
        }
        let tag = expected_format_tag();
        if !ct_eq_bytes(&data[10..18], &tag) {
            return None;
        }
        let flags = u16::from_le_bytes([data[4], data[5]]);
        let count = u32::from_le_bytes([data[6], data[7], data[8], data[9]]) as usize;
        let mut cursor = HEADER_LEN;
        let mut index = HashMap::with_capacity(count);

        for _ in 0..count {
            if cursor + 2 > data.len() {
                return None;
            }
            let key_len = u16::from_le_bytes([data[cursor], data[cursor + 1]]) as usize;
            cursor += 2;
            if cursor + key_len + 16 > data.len() {
                return None;
            }
            let key = std::str::from_utf8(&data[cursor..cursor + key_len])
                .ok()?
                .to_string();
            cursor += key_len;

            let offset = u64::from_le_bytes(data[cursor..cursor + 8].try_into().ok()?) as usize;
            let compressed_len =
                u32::from_le_bytes(data[cursor + 8..cursor + 12].try_into().ok()?) as usize;
            let raw_len =
                u32::from_le_bytes(data[cursor + 12..cursor + 16].try_into().ok()?) as usize;
            cursor += 16;

            if offset.checked_add(compressed_len)? > data.len() {
                return None;
            }

            index.insert(
                key,
                CdfEntry {
                    offset,
                    compressed_len,
                    raw_len,
                },
            );
        }

        let cap = index.len();
        Some(Self {
            data,
            flags,
            index,
            cache: Mutex::new(HashMap::with_capacity(cap)),
        })
    }

    fn decompress_entry(&self, entry: CdfEntry) -> Option<Vec<u8>> {
        let slice = &self.data[entry.offset..entry.offset + entry.compressed_len];
        if (self.flags & FLAG_DEFLATE) != 0 {
            let mut decoder = DeflateDecoder::new(slice);
            let mut out = Vec::with_capacity(entry.raw_len);
            decoder.read_to_end(&mut out).ok()?;
            Some(out)
        } else {
            Some(slice.to_vec())
        }
    }

    /// Decompresses and returns a fresh `Vec<u8>` for `key`.
    pub fn get_vec(&self, key: &str) -> Option<Vec<u8>> {
        let entry = *self.index.get(key)?;
        self.decompress_entry(entry)
    }

    /// Returns a cached `'static` byte slice for `key`, decompressing on first access.
    pub fn get_static(&self, key: &str) -> Option<&'static [u8]> {
        if let Ok(guard) = self.cache.lock()
            && let Some(&cached) = guard.get(key)
        {
            return Some(cached);
        }
        let bytes = self.get_vec(key)?;
        let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
        if let Ok(mut guard) = self.cache.lock() {
            if let Some(&existing) = guard.get(key) {
                return Some(existing);
            }
            guard.insert(key.to_string(), leaked);
        }
        Some(leaked)
    }

    /// Decompresses all requested `keys` in parallel and warms the `'static` cache.
    pub fn preload_keys_parallel(&self, keys: &[&str]) {
        let missing: Vec<(&str, CdfEntry)> = {
            let Ok(guard) = self.cache.lock() else {
                return;
            };
            keys.iter()
                .filter_map(|&k| {
                    if guard.contains_key(k) {
                        None
                    } else {
                        self.index.get(k).copied().map(|e| (k, e))
                    }
                })
                .collect()
        };
        if missing.is_empty() {
            return;
        }

        let results: Vec<(&str, Option<Vec<u8>>)> = std::thread::scope(|s| {
            let handles: Vec<_> = missing
                .into_iter()
                .map(|(k, entry)| s.spawn(move || (k, self.decompress_entry(entry))))
                .collect();
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        });

        if let Ok(mut guard) = self.cache.lock() {
            for (k, maybe_bytes) in results {
                if let Some(bytes) = maybe_bytes
                    && !guard.contains_key(k)
                {
                    let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
                    guard.insert(k.to_string(), leaked);
                }
            }
        }
    }
}

fn candidate_cdf_path(base_name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let path = dir.join(format!("{base_name}.cdf"));
    Path::new(&path).is_file().then_some(path)
}

/// Validates and normalizes an optional 64-character SHA-256 hex digest string to lowercase.
pub fn normalize_sha256_hex(digest: Option<&str>) -> Option<String> {
    let hex = digest?.trim();
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

/// Constant-time byte-slice equality comparison.
pub fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Computes the raw 32-byte SHA-256 digest of `data`.
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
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
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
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

/// Computes the lowercase 64-character hex SHA-256 digest of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    let bytes = sha256_bytes(data);
    let mut out = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}
