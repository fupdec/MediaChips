//! Host-local credential vault — port of `api/services/nas/credentials.ts`
//! (`createNasCredentialStore`). Files are `<dir>/<id>.enc` laid out as
//! `iv(12) | tag(16) | AES-256-GCM ciphertext`, keyed by `<dir>/master.key`
//! (32 random bytes) or `MEDIA_CHIPS_NAS_SECRET_KEY` (base64). The format is
//! byte-compatible with Node's `aes-256-gcm`, so vaults written by either
//! backend open in the other.
//!
//! AES-256 and GCM are implemented here because the crate has no crypto
//! dependency; random bytes come from the OS CSPRNG.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------- random

#[cfg(windows)]
#[link(name = "advapi32")]
extern "system" {
    // RtlGenRandom: the CSPRNG behind CryptGenRandom / BCryptGenRandom.
    #[link_name = "SystemFunction036"]
    fn rtl_gen_random(buffer: *mut u8, length: u32) -> u8;
}

/// Fill `buf` from the operating system CSPRNG.
pub(crate) fn fill_random(buf: &mut [u8]) {
    #[cfg(windows)]
    {
        for chunk in buf.chunks_mut(1 << 20) {
            // SAFETY: the pointer/length pair describes a valid writable slice.
            let ok = unsafe { rtl_gen_random(chunk.as_mut_ptr(), chunk.len() as u32) };
            assert!(ok != 0, "OS random generator failed");
        }
    }
    #[cfg(not(windows))]
    {
        use std::io::Read;
        fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(buf))
            .expect("OS random generator failed");
    }
}

pub(crate) fn random_bytes<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    fill_random(&mut out);
    out
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// RFC 4122 v4 UUID from the OS CSPRNG (Node `crypto.randomUUID`).
pub(crate) fn secure_uuid() -> String {
    let mut b = random_bytes::<16>();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex(&b);
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Node `Buffer.toString('base64url')` (no padding).
pub(crate) fn base64url(data: &[u8]) -> String {
    base64_encode(data).replace('+', "-").replace('/', "_").trim_end_matches('=').to_string()
}

pub(crate) fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Lenient decoder matching `Buffer.from(s, 'base64')` (accepts base64url,
/// skips unknown characters, stops at padding).
pub(crate) fn base64_decode_lenient(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => continue,
        } as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

// ---------------------------------------------------------------- AES-256

const SBOX: [u8; 256] = {
    let mut sbox = [0u8; 256];
    let (mut p, mut q) = (1u8, 1u8);
    loop {
        // p *= 3 in GF(2^8)
        p = p ^ (p << 1) ^ if p & 0x80 != 0 { 0x1b } else { 0 };
        // q /= 3
        q ^= q << 1;
        q ^= q << 2;
        q ^= q << 4;
        if q & 0x80 != 0 {
            q ^= 0x09;
        }
        let x = q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4);
        sbox[p as usize] = x ^ 0x63;
        if p == 1 {
            break;
        }
    }
    sbox[0] = 0x63;
    sbox
};

fn xtime(x: u8) -> u8 {
    (x << 1) ^ if x & 0x80 != 0 { 0x1b } else { 0 }
}

struct Aes256 {
    round_keys: [[u8; 16]; 15],
}

impl Aes256 {
    fn new(key: &[u8; 32]) -> Self {
        let mut w = [[0u8; 4]; 60];
        for i in 0..8 {
            w[i].copy_from_slice(&key[4 * i..4 * i + 4]);
        }
        let mut rcon = 1u8;
        for i in 8..60 {
            let mut t = w[i - 1];
            if i % 8 == 0 {
                t = [SBOX[t[1] as usize] ^ rcon, SBOX[t[2] as usize], SBOX[t[3] as usize], SBOX[t[0] as usize]];
                rcon = xtime(rcon);
            } else if i % 8 == 4 {
                t = t.map(|b| SBOX[b as usize]);
            }
            for j in 0..4 {
                w[i][j] = w[i - 8][j] ^ t[j];
            }
        }
        let mut round_keys = [[0u8; 16]; 15];
        for (r, rk) in round_keys.iter_mut().enumerate() {
            for c in 0..4 {
                rk[4 * c..4 * c + 4].copy_from_slice(&w[4 * r + c]);
            }
        }
        Self { round_keys }
    }

    fn encrypt_block(&self, block: &mut [u8; 16]) {
        let add = |s: &mut [u8; 16], k: &[u8; 16]| s.iter_mut().zip(k).for_each(|(a, b)| *a ^= b);
        add(block, &self.round_keys[0]);
        for round in 1..15 {
            for b in block.iter_mut() {
                *b = SBOX[*b as usize];
            }
            // ShiftRows (column-major state)
            let s = *block;
            for c in 0..4 {
                for r in 0..4 {
                    block[4 * c + r] = s[4 * ((c + r) % 4) + r];
                }
            }
            if round != 14 {
                for c in 0..4 {
                    let col = [block[4 * c], block[4 * c + 1], block[4 * c + 2], block[4 * c + 3]];
                    let all = col[0] ^ col[1] ^ col[2] ^ col[3];
                    for r in 0..4 {
                        block[4 * c + r] = col[r] ^ all ^ xtime(col[r] ^ col[(r + 1) % 4]);
                    }
                }
            }
            add(block, &self.round_keys[round]);
        }
    }
}

// ---------------------------------------------------------------- GCM

fn gf_mul(x: u128, y: u128) -> u128 {
    let mut z = 0u128;
    let mut v = y;
    for i in 0..128 {
        if (x >> (127 - i)) & 1 == 1 {
            z ^= v;
        }
        v = if v & 1 == 1 { (v >> 1) ^ (0xe1u128 << 120) } else { v >> 1 };
    }
    z
}

fn ghash(h: u128, aad: &[u8], ct: &[u8]) -> u128 {
    let mut y = 0u128;
    for data in [aad, ct] {
        for chunk in data.chunks(16) {
            let mut block = [0u8; 16];
            block[..chunk.len()].copy_from_slice(chunk);
            y = gf_mul(y ^ u128::from_be_bytes(block), h);
        }
    }
    let lens = ((aad.len() as u128 * 8) << 64) | (ct.len() as u128 * 8);
    gf_mul(y ^ lens, h)
}

fn ctr(aes: &Aes256, iv: &[u8; 12], start: u32, data: &mut [u8]) {
    let mut counter = start;
    for chunk in data.chunks_mut(16) {
        let mut block = [0u8; 16];
        block[..12].copy_from_slice(iv);
        block[12..].copy_from_slice(&counter.to_be_bytes());
        aes.encrypt_block(&mut block);
        chunk.iter_mut().zip(block).for_each(|(a, b)| *a ^= b);
        counter = counter.wrapping_add(1);
    }
}

fn tag(aes: &Aes256, iv: &[u8; 12], ct: &[u8]) -> [u8; 16] {
    let mut hb = [0u8; 16];
    aes.encrypt_block(&mut hb);
    let s = ghash(u128::from_be_bytes(hb), &[], ct);
    let mut j0 = [0u8; 16];
    j0[..12].copy_from_slice(iv);
    j0[15] = 1;
    aes.encrypt_block(&mut j0);
    (s ^ u128::from_be_bytes(j0)).to_be_bytes()
}

/// AES-256-GCM encrypt (96-bit IV, no AAD) → (ciphertext, tag).
pub(crate) fn gcm_encrypt(key: &[u8; 32], iv: &[u8; 12], plain: &[u8]) -> (Vec<u8>, [u8; 16]) {
    let aes = Aes256::new(key);
    let mut out = plain.to_vec();
    ctr(&aes, iv, 2, &mut out);
    let t = tag(&aes, iv, &out);
    (out, t)
}

/// AES-256-GCM decrypt; `None` when the tag does not authenticate.
pub(crate) fn gcm_decrypt(key: &[u8; 32], iv: &[u8; 12], ct: &[u8], expected: &[u8]) -> Option<Vec<u8>> {
    let aes = Aes256::new(key);
    let t = tag(&aes, iv, ct);
    if expected.len() != 16 || t.iter().zip(expected).fold(0u8, |acc, (a, b)| acc | (a ^ b)) != 0 {
        return None;
    }
    let mut out = ct.to_vec();
    ctr(&aes, iv, 2, &mut out);
    Some(out)
}

// ---------------------------------------------------------------- vault

#[derive(Debug, Clone)]
pub(crate) struct VaultError {
    pub code: &'static str,
    pub message: &'static str,
    pub status: u16,
}

fn secret_store(message: &'static str) -> VaultError {
    VaultError { code: "secret_store", message, status: 422 }
}

/// Host data root: `MEDIA_CHIPS_DATA_DIR`, else the app folder (`process.app_folder`).
pub(crate) fn data_root() -> PathBuf {
    crate::services::config_file::app_folder_base()
}

pub(crate) struct Vault {
    dir: PathBuf,
}

/// Write via temp file + fsync + rename (`writeFileDurably`).
pub(crate) fn write_durably(target: &Path, data: &[u8], exclusive: bool) -> std::io::Result<()> {
    if exclusive {
        let mut f = fs::OpenOptions::new().write(true).create_new(true).open(target)?;
        f.write_all(data)?;
        return f.sync_all();
    }
    let tmp = target.with_file_name(format!(
        ".{}.{}.tmp",
        target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        secure_uuid()
    ));
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

impl Vault {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn key(&self) -> Result<[u8; 32], VaultError> {
        let _ = fs::create_dir_all(&self.dir);
        if let Ok(configured) = std::env::var("MEDIA_CHIPS_NAS_SECRET_KEY") {
            if !configured.is_empty() {
                let bytes = base64_decode_lenient(&configured);
                return bytes
                    .try_into()
                    .map_err(|_| secret_store("NAS secret key must be 32 bytes encoded as base64."));
            }
        }
        let file = self.dir.join("master.key");
        if let Ok(meta) = fs::metadata(&file) {
            let has_enc = fs::read_dir(&self.dir)
                .map(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().ends_with(".enc")))
                .unwrap_or(false);
            if meta.len() != 32 && !has_enc {
                let _ = fs::remove_file(&file);
            }
        }
        if !file.exists() {
            if let Err(e) = write_durably(&file, &random_bytes::<32>(), true) {
                if e.kind() != std::io::ErrorKind::AlreadyExists {
                    return Err(secret_store("NAS secret storage is unavailable."));
                }
            }
        }
        fs::read(&file)
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| secret_store("NAS secret storage is unavailable."))
    }

    fn filename(&self, id: &str) -> Result<PathBuf, VaultError> {
        if id.len() != 36 || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
            return Err(secret_store("Invalid credential reference."));
        }
        Ok(self.dir.join(format!("{id}.enc")))
    }

    /// Decrypted JSON text; any failure is `credentials_required` (409).
    pub(crate) fn get(&self, id: &str) -> Result<String, VaultError> {
        let fail = VaultError {
            code: "credentials_required",
            message: "Re-enter the NAS password or SSH key on this computer.",
            status: 409,
        };
        let path = self.filename(id).map_err(|_| fail.clone())?;
        let content = fs::read(path).map_err(|_| fail.clone())?;
        if content.len() < 28 {
            return Err(fail);
        }
        let key = self.key().map_err(|_| fail.clone())?;
        let iv: [u8; 12] = content[..12].try_into().unwrap();
        let plain = gcm_decrypt(&key, &iv, &content[28..], &content[12..28]).ok_or_else(|| fail.clone())?;
        let text = String::from_utf8(plain).map_err(|_| fail.clone())?;
        serde_json::from_str::<serde_json::Value>(&text).map_err(|_| fail)?;
        Ok(text)
    }

    pub(crate) fn set(&self, id: &str, json: &str) -> Result<(), VaultError> {
        let target = self.filename(id)?;
        let key = self.key()?;
        let iv = random_bytes::<12>();
        let (ct, t) = gcm_encrypt(&key, &iv, json.as_bytes());
        let mut out = Vec::with_capacity(28 + ct.len());
        out.extend_from_slice(&iv);
        out.extend_from_slice(&t);
        out.extend_from_slice(&ct);
        write_durably(&target, &out, false).map_err(|_| secret_store("NAS secret storage is unavailable."))
    }

    pub(crate) fn has(&self, id: &str) -> Result<bool, VaultError> {
        Ok(self.filename(id)?.exists())
    }

    pub(crate) fn delete(&self, id: &str) -> Result<(), VaultError> {
        let _ = fs::remove_file(self.filename(id)?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn aes256_fips197_vector() {
        let key: [u8; 32] = unhex("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f").try_into().unwrap();
        let mut block: [u8; 16] = unhex("00112233445566778899aabbccddeeff").try_into().unwrap();
        Aes256::new(&key).encrypt_block(&mut block);
        assert_eq!(hex(&block), "8ea2b7ca516745bfeafc49904b496089");
    }

    #[test]
    fn gcm_nist_test_case_16_without_aad() {
        // GCM spec test case 15 (AES-256, 96-bit IV, no AAD).
        let key: [u8; 32] = unhex("feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308").try_into().unwrap();
        let iv: [u8; 12] = unhex("cafebabefacedbaddecaf888").try_into().unwrap();
        let pt = unhex("d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b391aafd255");
        let (ct, t) = gcm_encrypt(&key, &iv, &pt);
        assert_eq!(hex(&ct), "522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f662898015ad");
        assert_eq!(hex(&t), "b094dac5d93471bdec1a502270e3cc6c");
        assert_eq!(gcm_decrypt(&key, &iv, &ct, &t).unwrap(), pt);
        let mut bad = t;
        bad[0] ^= 1;
        assert!(gcm_decrypt(&key, &iv, &ct, &bad).is_none());
    }

    #[test]
    fn vault_roundtrip_and_validation() {
        let dir = std::env::temp_dir().join(format!("mc-vault-{}", secure_uuid()));
        let vault = Vault::new(dir.clone());
        let id = secure_uuid();
        assert!(!vault.has(&id).unwrap());
        vault.set(&id, r#"{"password":"x"}"#).unwrap();
        assert!(vault.has(&id).unwrap());
        assert_eq!(vault.get(&id).unwrap(), r#"{"password":"x"}"#);
        assert_eq!(fs::read(dir.join("master.key")).unwrap().len(), 32);
        assert_eq!(vault.has("nope").unwrap_err().message, "Invalid credential reference.");
        vault.delete(&id).unwrap();
        assert_eq!(vault.get(&id).unwrap_err().status, 409);
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
        assert_eq!(base64_decode_lenient(&base64_encode(b"hello!?")), b"hello!?");
        let _ = fs::remove_dir_all(dir);
    }
}

