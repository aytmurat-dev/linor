//! Key files of the teacher application (D.7).

use crate::error::{AppError, Result};
use linor_core::consts::{
    AAD_ORG_KEY, NONCE_LEN, PASSWORD_M_KIB, PASSWORD_P, PASSWORD_T, SALT_LEN, TEACHER_KEY_ENTROPY,
    TEACHER_KEY_FILE,
};
use linor_core::crypto::{derive_key, open, random_bytes, seal, KeyPair, Pk};
use linor_core::state::atomic_write;
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::Path;

const KDF: &str = "argon2id";
const AEAD: &str = "xchacha20poly1305";
/// Upper bounds for parameters read from a file: a damaged file must not eat the memory.
const MAX_M_KIB: u32 = 1_048_576;
const MAX_T: u32 = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kdf {
    alg: String,
    m_kib: u32,
    t: u32,
    p: u32,
    salt: String,
}

impl Kdf {
    fn derive(&self, password: &str) -> Result<[u8; 32]> {
        let damaged = || AppError::new("bad_key_file");
        if self.alg != KDF || self.m_kib > MAX_M_KIB || self.t > MAX_T || self.p > MAX_T {
            return Err(damaged());
        }
        let salt = hex::decode(&self.salt).map_err(|_| damaged())?;
        derive_key(password.as_bytes(), &salt, self.m_kib, self.t, self.p).map_err(|_| damaged())
    }
}

/// `org_key.json`: the organization seed encrypted with the administration password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrgKeyFile {
    v: u32,
    pub org_pk: Pk,
    kdf: Kdf,
    aead: String,
    nonce: String,
    ct: String,
}

impl OrgKeyFile {
    pub fn encrypt(org: &KeyPair, password: &str) -> Result<Self> {
        let salt = random_bytes::<SALT_LEN>()?;
        let key = derive_key(
            password.as_bytes(),
            &salt,
            PASSWORD_M_KIB,
            PASSWORD_T,
            PASSWORD_P,
        )?;
        let (nonce, ct) = seal(&key, AAD_ORG_KEY, &org.seed())?;
        Ok(Self {
            v: 1,
            org_pk: org.public(),
            kdf: Kdf {
                alg: KDF.into(),
                m_kib: PASSWORD_M_KIB,
                t: PASSWORD_T,
                p: PASSWORD_P,
                salt: hex::encode(salt),
            },
            aead: AEAD.into(),
            nonce: hex::encode(nonce),
            ct: hex::encode(ct),
        })
    }

    /// `wrong_password` when the password does not open the key.
    pub fn decrypt(&self, password: &str) -> Result<KeyPair> {
        let damaged = || AppError::new("bad_key_file");
        if self.v != 1 || self.aead != AEAD {
            return Err(damaged());
        }
        let ct = hex::decode(&self.ct).map_err(|_| damaged())?;
        let mut nonce = [0u8; NONCE_LEN];
        hex::decode_to_slice(&self.nonce, &mut nonce).map_err(|_| damaged())?;
        let key = self.kdf.derive(password)?;
        let mut plain =
            open(&key, AAD_ORG_KEY, &nonce, &ct).map_err(|_| AppError::new("wrong_password"))?;
        let pair = <&[u8; 32]>::try_from(plain.as_slice()).map(KeyPair::from_seed);
        plain.fill(0);
        std::hint::black_box(&plain);
        match pair {
            Ok(pair) if pair.public() == self.org_pk => Ok(pair),
            _ => Err(damaged()),
        }
    }
}

/// `meta.admin_pw`: the password of a deputy administrator, who has no key to encrypt.
#[derive(Debug, Serialize, Deserialize)]
pub struct PasswordHash {
    kdf: Kdf,
    hash: String,
}

impl PasswordHash {
    pub fn new(password: &str) -> Result<Self> {
        let salt = random_bytes::<SALT_LEN>()?;
        let kdf = Kdf {
            alg: KDF.into(),
            m_kib: PASSWORD_M_KIB,
            t: PASSWORD_T,
            p: PASSWORD_P,
            salt: hex::encode(salt),
        };
        let hash = kdf.derive(password)?;
        Ok(Self {
            kdf,
            hash: hex::encode(hash),
        })
    }

    pub fn check(&self, password: &str) -> Result<()> {
        let hash = hex::encode(self.kdf.derive(password)?);
        // Every byte is compared, so the time does not tell where they differ.
        let same = hash
            .bytes()
            .zip(self.hash.bytes())
            .fold(0, |acc, (a, b)| acc | (a ^ b))
            == 0;
        if same && hash.len() == self.hash.len() {
            Ok(())
        } else {
            Err(AppError::new("wrong_password"))
        }
    }
}

/// Reads the key of this application, or creates it at the first start.
pub fn load_teacher_key(dir: &Path) -> Result<KeyPair> {
    let path = dir.join(TEACHER_KEY_FILE);
    match std::fs::read(&path) {
        Ok(bytes) => {
            let seed = unprotect(&bytes)?;
            let seed = <&[u8; 32]>::try_from(seed.as_slice()).map_err(AppError::internal)?;
            Ok(KeyPair::from_seed(seed))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let key = KeyPair::generate()?;
            atomic_write(&path, &protect(&key.seed())?)?;
            Ok(key)
        }
        Err(e) => Err(AppError::internal(e)),
    }
}

#[cfg(windows)]
fn protect(seed: &[u8]) -> Result<Vec<u8>> {
    linor_win::dpapi::protect(seed, TEACHER_KEY_ENTROPY).map_err(AppError::internal)
}

#[cfg(windows)]
fn unprotect(bytes: &[u8]) -> Result<Vec<u8>> {
    linor_win::dpapi::unprotect(bytes, TEACHER_KEY_ENTROPY).map_err(AppError::internal)
}

// The product runs on Windows only. Elsewhere (tests, development) the seed is not wrapped.
#[cfg(not(windows))]
fn protect(seed: &[u8]) -> Result<Vec<u8>> {
    Ok([TEACHER_KEY_ENTROPY, seed].concat())
}

#[cfg(not(windows))]
fn unprotect(bytes: &[u8]) -> Result<Vec<u8>> {
    bytes
        .strip_prefix(TEACHER_KEY_ENTROPY)
        .map(<[u8]>::to_vec)
        .ok_or_else(|| AppError::new("internal"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn org_key_round_trip() {
        let org = KeyPair::generate().unwrap();
        let file = OrgKeyFile::encrypt(&org, "correct horse").unwrap();
        let text = serde_json::to_string(&file).unwrap();
        assert!(!text.contains(&org.seed_hex()));
        let file: OrgKeyFile = serde_json::from_str(&text).unwrap();
        assert_eq!(file.decrypt("correct horse").unwrap().seed(), org.seed());
        assert_eq!(file.decrypt("wrong").unwrap_err().code, "wrong_password");
        let mut swapped = file.clone();
        swapped.org_pk = KeyPair::generate().unwrap().public();
        assert_eq!(
            swapped.decrypt("correct horse").unwrap_err().code,
            "bad_key_file"
        );
        let mut huge = file;
        huge.kdf.m_kib = u32::MAX;
        assert_eq!(
            huge.decrypt("correct horse").unwrap_err().code,
            "bad_key_file"
        );
    }

    #[test]
    fn teacher_key_is_stable() {
        let dir = TempDir::new();
        let first = load_teacher_key(dir.path()).unwrap();
        let second = load_teacher_key(dir.path()).unwrap();
        assert_eq!(first.seed(), second.seed());
    }
}
