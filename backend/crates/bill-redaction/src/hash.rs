use sha2::{Digest, Sha256};

/// Deterministic lowercase SHA-256 hex digest.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex_encode(&digest)
}

/// Hash sanitized PNG frames in page order by concatenating the purified bytes.
pub fn sha256_hex_frames(frames: &[Vec<u8>]) -> String {
    let mut hasher = Sha256::new();
    for frame in frames {
        hasher.update(frame);
    }
    hex_encode(&hasher.finalize())
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}
