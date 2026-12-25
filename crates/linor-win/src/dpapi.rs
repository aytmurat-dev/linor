//! Data protected for the current Windows user (D.7).

use crate::error::{Ctx, Result};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_LOCAL_MACHINE, CRYPTPROTECT_UI_FORBIDDEN,
    CRYPT_INTEGER_BLOB,
};

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(bytes.len()).unwrap_or(0),
        // The functions only read their input.
        pbData: bytes.as_ptr().cast_mut(),
    }
}

/// Copies the result, wipes the original and frees it.
///
/// # Safety
/// `out` must be filled by one of the two functions and not freed yet.
unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    if out.pbData.is_null() {
        return Vec::new();
    }
    // SAFETY: the function returned `cbData` bytes at `pbData`, allocated with LocalAlloc.
    unsafe {
        let data = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let copy = data.to_vec();
        data.fill(0);
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        copy
    }
}

/// For the current Windows user; lost when an administrator resets the password of the user.
pub fn protect(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>> {
    protect_with(data, entropy, CRYPTPROTECT_UI_FORBIDDEN)
}

/// For this computer, whoever uses it: a copy of the file is of no use on another one.
pub fn protect_here(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>> {
    let flags = CRYPTPROTECT_UI_FORBIDDEN | CRYPTPROTECT_LOCAL_MACHINE;
    protect_with(data, entropy, flags)
}

fn protect_with(data: &[u8], entropy: &[u8], flags: u32) -> Result<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: both input blobs outlive the call; `out` is taken over by `take`.
    unsafe {
        CryptProtectData(
            &blob(data),
            PCWSTR::null(),
            Some(&blob(entropy)),
            None,
            None,
            flags,
            &mut out,
        )
        .ctx("CryptProtectData")?;
        Ok(take(out))
    }
}

pub fn unprotect(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as in `protect`.
    unsafe {
        CryptUnprotectData(
            &blob(data),
            None,
            Some(&blob(entropy)),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
        .ctx("CryptUnprotectData")?;
        Ok(take(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let secret = [7u8; 32];
        for protect in [protect, protect_here] {
            let wrapped = protect(&secret, b"entropy").unwrap();
            assert!(!wrapped.windows(32).any(|w| w == secret));
            assert_eq!(unprotect(&wrapped, b"entropy").unwrap(), secret);
            assert!(unprotect(&wrapped, b"other").is_err());
        }
        assert!(unprotect(b"garbage", b"entropy").is_err());
    }
}
