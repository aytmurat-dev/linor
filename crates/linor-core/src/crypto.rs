//! Keys, signatures, hashing and symmetric encryption (B.6).

use crate::consts::{NONCE_LEN, PIN_M_KIB, PIN_P, PIN_T, SALT_LEN};
use crate::error::{Error, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use rand::rngs::SysRng;
use rand::TryRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
pub use zeroize::Zeroizing;

/// Fills an array from the operating system's random number generator.
pub fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0u8; N];
    SysRng.try_fill_bytes(&mut out).map_err(|_| Error::Random)?;
    Ok(out)
}

/// Ed25519 public key as 64 lowercase hex characters.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ts_rs::TS)]
#[serde(try_from = "String", into = "String")]
#[ts(type = "string")]
pub struct Pk(String);

impl AsRef<str> for Pk {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Pk {
    pub fn new(s: impl Into<String>) -> Result<Self> {
        let s = s.into();
        let ok = s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if ok {
            Ok(Self(s))
        } else {
            Err(Error::InvalidKey)
        }
    }

    pub fn from_bytes(bytes: &[u8; 32]) -> Self {
        Self(hex::encode(bytes))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn to_bytes(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        // The constructor guarantees 64 hex characters, so this cannot fail.
        let _ = hex::decode_to_slice(&self.0, &mut out);
        out
    }

    /// Short computer code: first 8 hex characters as `XXXX-XXXX`.
    pub fn pc_code(&self) -> String {
        group4(&self.0[..8])
    }

    /// Long computer code: first 20 hex characters as `XXXX-XXXX-XXXX-XXXX-XXXX`.
    pub fn pc_code_long(&self) -> String {
        group4(&self.0[..20])
    }

    /// True when `input` equals the last 8 characters of the long code.
    /// Dashes, spaces and letter case are ignored.
    pub fn matches_code_tail(&self, input: &str) -> bool {
        let typed: String = input
            .chars()
            .filter(|c| *c != '-' && !c.is_whitespace())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        typed == self.0[12..20]
    }
}

fn group4(hex: &str) -> String {
    let upper = hex.to_ascii_uppercase();
    let groups: Vec<&str> = (0..upper.len())
        .step_by(4)
        .map(|i| &upper[i..i + 4])
        .collect();
    groups.join("-")
}

impl TryFrom<String> for Pk {
    type Error = Error;
    fn try_from(s: String) -> Result<Self> {
        Self::new(s)
    }
}

impl From<Pk> for String {
    fn from(pk: Pk) -> Self {
        pk.0
    }
}

impl fmt::Display for Pk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for Pk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Pk({})", self.0)
    }
}

/// Ed25519 key pair built from a 32-byte seed. The seed is wiped on drop.
#[derive(Clone)]
pub struct KeyPair(SigningKey);

impl KeyPair {
    pub fn generate() -> Result<Self> {
        Ok(Self::from_seed(&random_bytes::<32>()?))
    }

    pub fn from_seed(seed: &[u8; 32]) -> Self {
        Self(SigningKey::from_bytes(seed))
    }

    pub fn from_seed_hex(s: &str) -> Result<Self> {
        let mut seed = [0u8; 32];
        hex::decode_to_slice(s.trim(), &mut seed).map_err(|_| Error::InvalidKey)?;
        Ok(Self::from_seed(&seed))
    }

    pub fn seed(&self) -> Zeroizing<[u8; 32]> {
        Zeroizing::new(self.0.to_bytes())
    }

    pub fn seed_hex(&self) -> Zeroizing<String> {
        Zeroizing::new(hex::encode(self.seed()))
    }

    pub fn public(&self) -> Pk {
        Pk::from_bytes(self.0.verifying_key().as_bytes())
    }

    /// Signature as 128 lowercase hex characters.
    pub fn sign(&self, bytes: &[u8]) -> String {
        hex::encode(self.sign_raw(bytes))
    }

    pub fn sign_raw(&self, bytes: &[u8]) -> [u8; 64] {
        self.0.sign(bytes).to_bytes()
    }
}

impl fmt::Debug for KeyPair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "KeyPair({})", self.public())
    }
}

pub fn verify(pk: &Pk, bytes: &[u8], sig_hex: &str) -> bool {
    let mut sig = [0u8; 64];
    hex::decode_to_slice(sig_hex, &mut sig).is_ok() && verify_raw(pk, bytes, &sig)
}

pub fn verify_raw(pk: &Pk, bytes: &[u8], sig: &[u8; 64]) -> bool {
    match VerifyingKey::from_bytes(&pk.to_bytes()) {
        Ok(key) => key
            .verify_strict(bytes, &Signature::from_bytes(sig))
            .is_ok(),
        Err(_) => false,
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// `org` field of a discovery probe: first 16 hex characters of sha256(org_pk bytes).
pub fn org_hash(pk: &Pk) -> String {
    let mut h = sha256_hex(&pk.to_bytes());
    h.truncate(16);
    h
}

/// Argon2id key derivation.
pub fn derive_key(
    password: &[u8],
    salt: &[u8],
    m_kib: u32,
    t: u32,
    p: u32,
) -> Result<Zeroizing<[u8; 32]>> {
    let params = Params::new(m_kib, t, p, Some(32)).map_err(|_| Error::Kdf)?;
    let mut out = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password, salt, &mut *out)
        .map_err(|_| Error::Kdf)?;
    Ok(out)
}

/// A PIN is 4 to 6 digits (F.7).
pub fn valid_pin(pin: &str) -> bool {
    (4..=6).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

/// Hash of a PIN with the B.6 parameters and a new salt: `(salt, hash)`, both hex.
pub fn hash_pin(pin: &str) -> Result<(String, String)> {
    let salt = random_bytes::<SALT_LEN>()?;
    let hash = derive_key(pin.as_bytes(), &salt, PIN_M_KIB, PIN_T, PIN_P)?;
    Ok((hex::encode(salt), hex::encode(hash)))
}

/// The PIN gives this hash; a broken salt or hash never matches.
pub fn verify_pin(pin: &str, salt_hex: &str, hash_hex: &str) -> bool {
    let (Ok(salt), Ok(want)) = (hex::decode(salt_hex), hex::decode(hash_hex)) else {
        return false;
    };
    if !valid_pin(pin) || salt.len() != SALT_LEN || want.len() != 32 {
        return false;
    }
    match derive_key(pin.as_bytes(), &salt, PIN_M_KIB, PIN_T, PIN_P) {
        // Every byte is compared, so the time does not tell where they differ.
        Ok(got) => got.iter().zip(&want).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0,
        Err(_) => false,
    }
}

/// XChaCha20-Poly1305 encryption with a random nonce. Returns `(nonce, ciphertext)`.
pub fn seal(key: &[u8; 32], aad: &[u8], plaintext: &[u8]) -> Result<([u8; NONCE_LEN], Vec<u8>)> {
    let nonce = random_bytes::<NONCE_LEN>()?;
    let msg = Payload {
        msg: plaintext,
        aad,
    };
    let ct = XChaCha20Poly1305::new(&Key::from(*key))
        .encrypt(&XNonce::from(nonce), msg)
        .map_err(|_| Error::Encrypt)?;
    Ok((nonce, ct))
}

pub fn open(key: &[u8; 32], aad: &[u8], nonce: &[u8; NONCE_LEN], ct: &[u8]) -> Result<Vec<u8>> {
    XChaCha20Poly1305::new(&Key::from(*key))
        .decrypt(&XNonce::from(*nonce), Payload { msg: ct, aad })
        .map_err(|_| Error::Decrypt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_hash_and_check() {
        assert!(valid_pin("0123") && valid_pin("123456"));
        for bad in ["123", "1234567", "12a4", "١٢٣٤", ""] {
            assert!(!valid_pin(bad), "{bad}");
        }
        let (salt, hash) = hash_pin("0420").unwrap();
        assert_eq!((salt.len(), hash.len()), (SALT_LEN * 2, 64));
        assert!(verify_pin("0420", &salt, &hash));
        assert!(!verify_pin("0421", &salt, &hash));
        assert!(!verify_pin("420", &salt, &hash));
        assert!(!verify_pin("0420", "zz", &hash));
        assert!(!verify_pin("0420", &salt, &hash[..62]));
        // A new salt every time.
        assert_ne!(hash_pin("0420").unwrap().0, salt);
    }

    #[test]
    fn pk_accepts_only_lowercase_hex() {
        let pk = KeyPair::generate().unwrap().public();
        assert!(Pk::new(pk.as_str()).is_ok());
        assert!(Pk::new("A".repeat(64)).is_err());
        assert!(Pk::new("a".repeat(63)).is_err());
        assert!(serde_json::from_str::<Pk>("\"zz\"").is_err());
        assert_eq!(Pk::from_bytes(&pk.to_bytes()), pk);
    }

    #[test]
    fn seed_round_trip_and_signature() {
        let a = KeyPair::generate().unwrap();
        let b = KeyPair::from_seed_hex(&a.seed_hex()).unwrap();
        assert_eq!(a.public(), b.public());
        let sig = a.sign(b"hello");
        assert!(verify(&b.public(), b"hello", &sig));
        assert!(!verify(&b.public(), b"hellO", &sig));
        assert!(!verify(
            &KeyPair::generate().unwrap().public(),
            b"hello",
            &sig
        ));
        assert!(!verify(&b.public(), b"hello", "00"));
    }

    #[test]
    fn sha256_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(org_hash(&KeyPair::generate().unwrap().public()).len(), 16);
    }

    #[test]
    fn open_fails_with_wrong_key_or_aad() {
        let key = [7u8; 32];
        let (nonce, ct) = seal(&key, b"aad", b"secret").unwrap();
        assert_eq!(open(&key, b"aad", &nonce, &ct).unwrap(), b"secret");
        assert!(open(&[8u8; 32], b"aad", &nonce, &ct).is_err());
        assert!(open(&key, b"other", &nonce, &ct).is_err());
    }

    #[test]
    fn derive_key_depends_on_password_and_salt() {
        let a = derive_key(b"password", &[1; 16], 64, 1, 1).unwrap();
        assert_eq!(a, derive_key(b"password", &[1; 16], 64, 1, 1).unwrap());
        assert_ne!(a, derive_key(b"Password", &[1; 16], 64, 1, 1).unwrap());
        assert_ne!(a, derive_key(b"password", &[2; 16], 64, 1, 1).unwrap());
    }

    #[test]
    fn computer_codes() {
        let pk = Pk::new(format!("0123456789abcdef0123{}", "0".repeat(44))).unwrap();
        assert_eq!(pk.pc_code(), "0123-4567");
        assert_eq!(pk.pc_code_long(), "0123-4567-89AB-CDEF-0123");
        assert!(pk.pc_code_long().starts_with(&pk.pc_code()));
        assert!(pk.matches_code_tail("CDEF-0123"));
        assert!(pk.matches_code_tail(" cdef0123 "));
        assert!(!pk.matches_code_tail("0123-4567"));
        assert!(!pk.matches_code_tail(""));
    }
}
