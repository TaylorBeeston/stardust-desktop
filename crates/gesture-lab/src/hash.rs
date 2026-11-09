//! Content identity for local artifacts: FNV-1a 64-bit, prefixed with the algorithm name.
//! This detects accidental change and links lineage; it is NOT a cryptographic/security hash.

pub fn content_hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("fnv1a64:{h:016x}")
}
