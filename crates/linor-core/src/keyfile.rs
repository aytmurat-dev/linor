//! A signing key encrypted with a password (D.7): of the organization, of a deputy, of the releases.

use crate::consts::{AAD_ORG_KEY, NONCE_LEN, PASSWORD_M_KIB, PASSWORD_P, PASSWORD_T, SALT_LEN};
use crate::crypto::{derive_key, open, random_bytes, seal, KeyPair, Pk};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

const DAMAGED: Error = Error::InvalidDoc("key file");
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
    fn derive(&self, password: &str) -> Result<Zeroizing<[u8; 32]>> {
        if self.alg != KDF || self.m_kib > MAX_M_KIB || self.t > MAX_T || self.p > MAX_T {
            return Err(DAMAGED);
        }
        let salt = hex::decode(&self.salt).map_err(|_| DAMAGED)?;
        derive_key(password.as_bytes(), &salt, self.m_kib, self.t, self.p).map_err(|_| DAMAGED)
    }
}

/// For example `org_key.json`: the seed of the organization and the administration password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyFile {
    v: u32,
    /// Public half of the encrypted key; the name is from the first use.
    pub org_pk: Pk,
    kdf: Kdf,
    aead: String,
    nonce: String,
    ct: String,
}

impl KeyFile {
    pub fn encrypt(key_pair: &KeyPair, password: &str) -> Result<Self> {
        let salt = random_bytes::<SALT_LEN>()?;
        let key = derive_key(
            password.as_bytes(),
            &salt,
            PASSWORD_M_KIB,
            PASSWORD_T,
            PASSWORD_P,
        )?;
        let (nonce, ct) = seal(&key, AAD_ORG_KEY, &*key_pair.seed())?;
        Ok(Self {
            v: 1,
            org_pk: key_pair.public(),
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

    /// `Error::Decrypt` when the password does not open the key.
    pub fn decrypt(&self, password: &str) -> Result<KeyPair> {
        if self.v != 1 || self.aead != AEAD {
            return Err(DAMAGED);
        }
        let ct = hex::decode(&self.ct).map_err(|_| DAMAGED)?;
        let mut nonce = [0u8; NONCE_LEN];
        hex::decode_to_slice(&self.nonce, &mut nonce).map_err(|_| DAMAGED)?;
        let key = self.kdf.derive(password)?;
        let mut plain = open(&key, AAD_ORG_KEY, &nonce, &ct)?;
        let pair = <&[u8; 32]>::try_from(plain.as_slice()).map(KeyPair::from_seed);
        plain.fill(0);
        std::hint::black_box(&plain);
        match pair {
            Ok(pair) if pair.public() == self.org_pk => Ok(pair),
            _ => Err(DAMAGED),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let org = KeyPair::generate().unwrap();
        let file = KeyFile::encrypt(&org, "correct horse").unwrap();
        let text = serde_json::to_string(&file).unwrap();
        assert!(!text.contains(&*org.seed_hex()));
        let file: KeyFile = serde_json::from_str(&text).unwrap();
        assert_eq!(file.decrypt("correct horse").unwrap().seed(), org.seed());
        assert!(matches!(file.decrypt("wrong"), Err(Error::Decrypt)));
        let mut swapped = file.clone();
        swapped.org_pk = KeyPair::generate().unwrap().public();
        assert!(matches!(
            swapped.decrypt("correct horse"),
            Err(Error::InvalidDoc(_))
        ));
        let mut huge = file;
        huge.kdf.m_kib = u32::MAX;
        assert!(matches!(
            huge.decrypt("correct horse"),
            Err(Error::InvalidDoc(_))
        ));
    }
}
