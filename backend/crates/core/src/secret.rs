//! AES-256-GCM for values that must not sit in the database in plaintext.
//!
//! Key handling: `POSTMIN_SECRET_KEY` (base64, 32 bytes) wins. Otherwise a key file is
//! generated next to the database (`<db>.key`, mode 0600) so secrets survive restarts
//! without extra configuration. Losing that file means losing the secrets, not the app.

use aes_gcm::aead::{Aead, KeyInit, OsRng};
use aes_gcm::{AeadCore, Aes256Gcm, Nonce};
use std::path::Path;

pub const NONCE_LEN: usize = 12;

#[derive(Debug)]
pub enum SecretError {
    Key(String),
    Decrypt,
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SecretError::Key(m) => write!(f, "secret key: {m}"),
            SecretError::Decrypt => write!(f, "ciphertext tidak bisa didekripsi (key salah?)"),
        }
    }
}
impl std::error::Error for SecretError {}

/// A 32-byte AES-256 key. Never serialized: no `Serialize`, no `Debug` of the bytes.
pub struct SecretKey([u8; 32]);

impl SecretKey {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        SecretKey(bytes)
    }

    /// Base64 form, as accepted by `POSTMIN_SECRET_KEY`.
    pub fn to_base64(&self) -> String {
        crate::base64_encode(&self.0)
    }

    pub fn from_env(varname: &str) -> Option<Result<Self, SecretError>> {
        std::env::var(varname).ok().map(|v| {
            let raw = crate::base64_decode(v.trim())
                .ok_or_else(|| SecretError::Key(format!("{varname} bukan base64")))?;
            if raw.len() != 32 {
                return Err(SecretError::Key(format!(
                    "{varname} harus 32 byte (sekarang {})",
                    raw.len()
                )));
            }
            let mut key = [0u8; 32];
            key.copy_from_slice(&raw);
            Ok(SecretKey(key))
        })
    }

    /// Load the key file, or create it with a fresh random key (0600).
    pub fn load_or_create(path: &Path) -> Result<Self, SecretError> {
        if let Ok(text) = std::fs::read_to_string(path) {
            let raw = crate::base64_decode(text.trim())
                .ok_or_else(|| SecretError::Key(format!("{} rusak", path.display())))?;
            if raw.len() != 32 {
                return Err(SecretError::Key(format!(
                    "{} bukan 32 byte",
                    path.display()
                )));
            }
            let mut key = [0u8; 32];
            key.copy_from_slice(&raw);
            return Ok(SecretKey(key));
        }

        let key = Self::generate()?;
        std::fs::write(path, key.to_base64())
            .map_err(|e| SecretError::Key(format!("gagal menulis {}: {e}", path.display())))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(key)
    }

    pub fn generate() -> Result<Self, SecretError> {
        use aes_gcm::aead::rand_core::RngCore;
        let mut bytes = [0u8; 32];
        OsRng
            .try_fill_bytes(&mut bytes)
            .map_err(|e| SecretError::Key(e.to_string()))?;
        Ok(SecretKey(bytes))
    }

    /// Returns `nonce || ciphertext`, base64. Random nonce per call.
    pub fn encrypt(&self, plaintext: &str) -> String {
        let cipher = Aes256Gcm::new_from_slice(&self.0).expect("32-byte key");
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ct = cipher
            .encrypt(&nonce, plaintext.as_bytes())
            .expect("AES-GCM encrypt cannot fail with a valid key");
        let mut out = Vec::with_capacity(NONCE_LEN + ct.len());
        out.extend_from_slice(nonce.as_slice());
        out.extend_from_slice(&ct);
        crate::base64_encode(&out)
    }

    pub fn decrypt(&self, encoded: &str) -> Result<String, SecretError> {
        let raw = crate::base64_decode(encoded.trim()).ok_or(SecretError::Decrypt)?;
        if raw.len() <= NONCE_LEN {
            return Err(SecretError::Decrypt);
        }
        let (nonce, ct) = raw.split_at(NONCE_LEN);
        let cipher = Aes256Gcm::new_from_slice(&self.0).map_err(|_| SecretError::Decrypt)?;
        let plain = cipher
            .decrypt(Nonce::from_slice(nonce), ct)
            .map_err(|_| SecretError::Decrypt)?;
        String::from_utf8(plain).map_err(|_| SecretError::Decrypt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_with_fresh_nonce_each_time() {
        let key = SecretKey::from_bytes([7u8; 32]);
        let a = key.encrypt("token-rahasia");
        let b = key.encrypt("token-rahasia");
        assert_ne!(a, b, "nonce acak: ciphertext harus beda");
        assert_eq!(key.decrypt(&a).unwrap(), "token-rahasia");
        assert_eq!(key.decrypt(&b).unwrap(), "token-rahasia");
    }

    #[test]
    fn wrong_key_and_tampering_fail() {
        let k1 = SecretKey::from_bytes([1u8; 32]);
        let k2 = SecretKey::from_bytes([2u8; 32]);
        let ct = k1.encrypt("x");
        assert!(matches!(k2.decrypt(&ct), Err(SecretError::Decrypt)));
        assert!(matches!(
            k1.decrypt("bukan-base64!!"),
            Err(SecretError::Decrypt)
        ));
        assert!(matches!(k1.decrypt("AAAA"), Err(SecretError::Decrypt)));
    }

    #[test]
    fn key_file_is_created_once_and_reused() {
        let dir = std::env::temp_dir().join(format!("pm-key-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("k.key");
        let _ = std::fs::remove_file(&path);

        let k1 = SecretKey::load_or_create(&path).unwrap();
        let ct = k1.encrypt("hello");
        let k2 = SecretKey::load_or_create(&path).unwrap();
        assert_eq!(k2.decrypt(&ct).unwrap(), "hello");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "key file harus 0600");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn env_key_parsing() {
        let key = SecretKey::from_bytes([9u8; 32]);
        std::env::set_var("PM_TEST_KEY", key.to_base64());
        assert!(SecretKey::from_env("PM_TEST_KEY").unwrap().is_ok());
        std::env::set_var("PM_TEST_KEY_BAD", "c2hvcnQ=");
        assert!(SecretKey::from_env("PM_TEST_KEY_BAD").unwrap().is_err());
        std::env::remove_var("PM_TEST_KEY");
        std::env::remove_var("PM_TEST_KEY_BAD");
    }
}
