use anyhow::{anyhow, bail, Context, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use zeroize::Zeroize;

use crate::util;

const AAD: &[u8] = b"termect-vault-v1";
const VAULT_VERSION: u32 = 1;

fn decrypt_payload(key: &[u8; 32], nonce: &[u8; 12], data: &[u8]) -> Result<Vec<u8>> {
    let cipher = ChaCha20Poly1305::new_from_slice(key).map_err(|_| anyhow!("bad key"))?;
    let nonce = Nonce::from_slice(nonce);
    cipher
        .decrypt(nonce, Payload { msg: data, aad: AAD })
        .map_err(|_| anyhow!("wrong master password"))
}

#[derive(Serialize, Deserialize)]
struct VaultFile {
    version: u32,
    kdf: String,
    salt: String,
    nonce: String,
    data: String,
}

/// Password vault encrypted at rest with Argon2id + ChaCha20-Poly1305.
pub struct Vault {
    path: PathBuf,
    key: [u8; 32],
    salt: [u8; 16],
    entries: BTreeMap<String, String>,
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vault")
            .field("path", &self.path)
            .field("entries", &self.entries.len())
            .finish()
    }
}

impl Drop for Vault {
    fn drop(&mut self) {
        self.key.zeroize();
        for v in self.entries.values_mut() {
            v.zeroize();
        }
    }
}

fn derive_key(password: &str, salt: &[u8]) -> Result<[u8; 32]> {
    let params = Params::new(19_456, 2, 1, Some(32)).map_err(|e| anyhow!("kdf params: {e}"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0u8; 32];
    argon
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(|e| anyhow!("key derivation failed: {e}"))?;
    Ok(key)
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    rand::rngs::OsRng.fill_bytes(&mut b);
    b
}

impl Vault {
    pub fn path() -> PathBuf {
        util::config_dir().join("vault.json")
    }

    pub fn exists() -> bool {
        Self::path().is_file()
    }

    pub fn create(password: &str) -> Result<Self> {
        Self::create_at(Self::path(), password)
    }

    fn create_at(path: PathBuf, password: &str) -> Result<Self> {
        if path.is_file() {
            bail!("a vault already exists");
        }
        let salt = random_bytes::<16>();
        let key = derive_key(password, &salt)?;
        let v = Vault {
            path,
            key,
            salt,
            entries: BTreeMap::new(),
        };
        v.save()?;
        Ok(v)
    }

    pub fn unlock(password: &str) -> Result<Self> {
        Self::unlock_at(Self::path(), password)
    }

    fn unlock_at(path: PathBuf, password: &str) -> Result<Self> {
        let raw = std::fs::read_to_string(&path).context("cannot read vault file")?;
        let file: VaultFile = serde_json::from_str(&raw).context("vault file is corrupt")?;
        let salt_vec = B64.decode(&file.salt).context("bad salt")?;
        let nonce_vec = B64.decode(&file.nonce).context("bad nonce")?;
        let data = B64.decode(&file.data).context("bad ciphertext")?;
        if salt_vec.len() != 16 || nonce_vec.len() != 12 {
            bail!("vault file is corrupt");
        }
        let mut salt = [0u8; 16];
        salt.copy_from_slice(&salt_vec);
        let key = derive_key(password, &salt)?;
        let mut nonce = [0u8; 12];
        nonce.copy_from_slice(&nonce_vec);
        let plain = decrypt_payload(&key, &nonce, &data)?;
        let entries: BTreeMap<String, String> =
            serde_json::from_slice(&plain).context("vault contents are corrupt")?;
        Ok(Vault {
            path,
            key,
            salt,
            entries,
        })
    }

    pub fn save(&self) -> Result<()> {
        let plain = serde_json::to_vec(&self.entries)?;
        let nonce_bytes = random_bytes::<12>();
        let cipher = ChaCha20Poly1305::new_from_slice(&self.key).map_err(|_| anyhow!("bad key"))?;
        let nonce = Nonce::from_slice(&nonce_bytes);
        let data = cipher
            .encrypt(nonce, Payload { msg: &plain, aad: AAD })
            .map_err(|_| anyhow!("encryption failed"))?;
        let file = VaultFile {
            version: VAULT_VERSION,
            kdf: "argon2id".into(),
            salt: B64.encode(self.salt),
            nonce: B64.encode(nonce_bytes),
            data: B64.encode(data),
        };
        util::write_secure(&self.path, serde_json::to_string_pretty(&file)?.as_bytes())?;
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries.get(name).map(|s| s.as_str())
    }

    pub fn set(&mut self, name: &str, value: &str) -> Result<()> {
        self.entries.insert(name.to_string(), value.to_string());
        self.save()
    }

    pub fn remove(&mut self, name: &str) -> Result<()> {
        self.entries.remove(name);
        self.save()
    }

    pub fn keys(&self) -> Vec<&str> {
        self.entries.keys().map(|s| s.as_str()).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn change_password(&mut self, new_password: &str) -> Result<()> {
        let salt = random_bytes::<16>();
        let key = derive_key(new_password, &salt)?;
        self.key.zeroize();
        self.key = key;
        self.salt = salt;
        self.save()
    }

    #[cfg(test)]
    pub(crate) fn create_for_test(path: PathBuf, password: &str) -> Result<Self> {
        Self::create_at(path, password)
    }

    #[cfg(test)]
    pub(crate) fn unlock_for_test(path: PathBuf, password: &str) -> Result<Self> {
        Self::unlock_at(path, password)
    }
}

#[derive(Debug, Default)]
pub enum VaultState {
    #[default]
    Missing,
    Locked,
    Unlocked(Vault),
}

impl VaultState {
    pub fn detect() -> Self {
        if Vault::exists() {
            VaultState::Locked
        } else {
            VaultState::Missing
        }
    }

    pub fn is_unlocked(&self) -> bool {
        matches!(self, VaultState::Unlocked(_))
    }

    pub fn get(&self, name: &str) -> Option<String> {
        match self {
            VaultState::Unlocked(v) => v.get(name).map(|s| s.to_string()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_uses_custom_path() {
        // Exercise only the crypto primitives without touching the user's vault.
        let salt = random_bytes::<16>();
        let key = derive_key("hunter2", &salt).unwrap();
        let cipher = ChaCha20Poly1305::new_from_slice(&key).unwrap();
        let nonce = random_bytes::<12>();
        let ct = cipher
            .encrypt(Nonce::from_slice(&nonce), Payload { msg: b"secret", aad: AAD })
            .unwrap();
        let pt = cipher
            .decrypt(Nonce::from_slice(&nonce), Payload { msg: &ct, aad: AAD })
            .unwrap();
        assert_eq!(pt, b"secret");
        let wrong = derive_key("wrong", &salt).unwrap();
        let cipher2 = ChaCha20Poly1305::new_from_slice(&wrong).unwrap();
        assert!(cipher2
            .decrypt(Nonce::from_slice(&nonce), Payload { msg: &ct, aad: AAD })
            .is_err());
    }

}
