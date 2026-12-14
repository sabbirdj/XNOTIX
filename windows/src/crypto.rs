//! The cryptography that Windows has built in, so the widget doesn't bring its own.

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::*;
use windows::core::PCWSTR;

pub const NONCE: usize = 12;
pub const TAG: usize = 16;

pub fn random(buffer: &mut [u8]) {
    // Without secure random numbers nothing here is safe, so stop instead of going on.
    unsafe { BCryptGenRandom(None, buffer, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().expect("no random numbers");
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut hash = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) }.ok().expect("no SHA-256");
    hash
}

/// An AES-256-GCM key.
pub struct Key(BCRYPT_KEY_HANDLE);

// Windows allows using a key from several threads.
unsafe impl Send for Key {}
unsafe impl Sync for Key {}

impl Key {
    pub fn new(secret: &[u8; 32]) -> Self {
        let mut key = BCRYPT_KEY_HANDLE::default();
        unsafe { BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut key, None, secret, 0) }.ok().expect("no AES");
        Self(key)
    }

    /// Returns nonce + ciphertext + tag. The label isn't sent, but the other side needs the same one.
    pub fn seal(&self, plain: &[u8], label: &[u8]) -> Vec<u8> {
        let mut data = vec![0; NONCE + plain.len() + TAG];
        random(&mut data[..NONCE]);
        let (nonce, rest) = data.split_at_mut(NONCE);
        let (cipher, tag) = rest.split_at_mut(plain.len());
        let info = info(nonce, tag, label);
        let mut written = 0;
        unsafe { BCryptEncrypt(self.0, Some(plain), Some(&info as *const _ as *const _), None, Some(cipher), &mut written, BCRYPT_FLAGS(0)) }
            .ok()
            .expect("encryption failed");
        data
    }

    /// None if the data was made with another key or label, or was changed on the way.
    pub fn open(&self, data: &[u8], label: &[u8]) -> Option<Vec<u8>> {
        if data.len() < NONCE + TAG {
            return None;
        }
        let (nonce, rest) = data.split_at(NONCE);
        let (cipher, tag) = rest.split_at(rest.len() - TAG);
        let info = info(nonce, tag, label);
        let mut plain = vec![0; cipher.len()];
        let mut written = 0;
        unsafe { BCryptDecrypt(self.0, Some(cipher), Some(&info as *const _ as *const _), None, Some(&mut plain), &mut written, BCRYPT_FLAGS(0)) }
            .is_ok()
            .then_some(plain)
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { BCryptDestroyKey(self.0) };
    }
}

fn info(nonce: &[u8], tag: &[u8], label: &[u8]) -> BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
    BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
        cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
        dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
        pbNonce: nonce.as_ptr() as *mut _,
        cbNonce: nonce.len() as u32,
        pbAuthData: label.as_ptr() as *mut _,
        cbAuthData: label.len() as u32,
        pbTag: tag.as_ptr() as *mut _,
        cbTag: tag.len() as u32,
        ..Default::default()
    }
}

/// Whether this RSA key signed the hash, with PSS and SHA-256. The key is only its modulus, because practically
/// every key has the same exponent.
pub fn is_signed(modulus: &[u8], hash: &[u8; 32], signature: &[u8]) -> bool {
    const EXPONENT: [u8; 3] = [1, 0, 1];
    let head = [BCRYPT_RSAPUBLIC_MAGIC.0, modulus.len() as u32 * 8, EXPONENT.len() as u32, modulus.len() as u32, 0, 0];
    let blob: Vec<u8> = head.iter().flat_map(|n| n.to_le_bytes()).chain(EXPONENT).chain(modulus.iter().copied()).collect();
    let padding = BCRYPT_PSS_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM, cbSalt: 32 };
    let mut key = BCRYPT_KEY_HANDLE::default();
    unsafe {
        if BCryptImportKeyPair(BCRYPT_RSA_ALG_HANDLE, None, BCRYPT_RSAPUBLIC_BLOB, &mut key, &blob, 0).is_err() {
            return false;
        }
        let result = BCryptVerifySignature(key, Some(&padding as *const _ as *const _), hash, signature, BCRYPT_PAD_PSS);
        let _ = BCryptDestroyKey(key);
        result.is_ok()
    }
}

/// A key that only lives for one test: its modulus, and a function that signs a hash with it.
#[cfg(test)]
pub fn test_signer() -> (Vec<u8>, impl Fn(&[u8; 32]) -> Vec<u8>) {
    let (mut key, mut blob, mut size) = (BCRYPT_KEY_HANDLE::default(), vec![0; 1024], 0);
    unsafe {
        BCryptGenerateKeyPair(BCRYPT_RSA_ALG_HANDLE, &mut key, 2048, 0).ok().unwrap();
        BCryptFinalizeKeyPair(key, 0).ok().unwrap();
        BCryptExportKey(key, None, BCRYPT_RSAPUBLIC_BLOB, Some(&mut blob), &mut size, 0).ok().unwrap();
    }
    let modulus = blob[size as usize - 256..size as usize].to_vec();
    (modulus, move |hash| {
        let padding = BCRYPT_PSS_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM, cbSalt: 32 };
        let (mut signature, mut size) = (vec![0; 256], 0);
        unsafe { BCryptSignHash(key, Some(&padding as *const _ as *const _), hash, Some(&mut signature), &mut size, BCRYPT_PAD_PSS) }.ok().unwrap();
        signature
    })
}

/// Encrypts something so that only this Windows user can read it.
pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    convert(data, |input, output| unsafe { CryptProtectData(input, PCWSTR::null(), None, None, None, 0, output) })
}

pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    convert(data, |input, output| unsafe { CryptUnprotectData(input, None, None, None, None, 0, output) })
}

fn convert<R: Succeeded>(data: &[u8], call: impl Fn(&CRYPT_INTEGER_BLOB, &mut CRYPT_INTEGER_BLOB) -> R) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut _ };
    let mut output = CRYPT_INTEGER_BLOB::default();
    if !call(&input, &mut output).succeeded() || output.pbData.is_null() {
        return None;
    }
    unsafe {
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData as *mut _)));
        Some(result)
    }
}

trait Succeeded {
    fn succeeded(&self) -> bool;
}

impl Succeeded for windows::core::Result<()> {
    fn succeeded(&self) -> bool {
        self.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_hash() {
        assert_eq!(sha256(b"abc")[..4], [0xba, 0x78, 0x16, 0xbf]);
    }

    #[test]
    fn sealed_data_opens_only_unchanged() {
        let key = Key::new(&sha256(b"code"));
        let mut data = key.seal(b"hello", b"label");
        assert_eq!(key.open(&data, b"label").unwrap(), b"hello");
        assert!(key.open(&data, b"other").is_none());
        assert!(Key::new(&sha256(b"wrong")).open(&data, b"label").is_none());
        data[NONCE] ^= 1;
        assert!(key.open(&data, b"label").is_none());
        assert!(key.open(&[0; 5], b"label").is_none());
        assert_eq!(key.open(&key.seal(b"", b""), b"").unwrap(), b"");
    }

    #[test]
    fn signatures_belong_to_one_key_and_one_text() {
        let ((key, sign), (other, _)) = (test_signer(), test_signer());
        let mut signature = sign(&sha256(b"hello"));
        assert!(is_signed(&key, &sha256(b"hello"), &signature));
        assert!(!is_signed(&key, &sha256(b"hallo"), &signature) && !is_signed(&other, &sha256(b"hello"), &signature));
        assert!(!is_signed(&key, &sha256(b"hello"), &signature[1..]) && !is_signed(&[], &sha256(b"hello"), &signature));
        signature[7] ^= 1;
        assert!(!is_signed(&key, &sha256(b"hello"), &signature));
    }

    #[test]
    fn protected_data_comes_back() {
        assert_eq!(unprotect(&protect(b"secret").unwrap()).unwrap(), b"secret");
        assert!(unprotect(b"damaged").is_none());
    }
}
