//! The cryptography, from libraries that are written in Rust.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use rsa::traits::SignatureScheme;
use rsa::{BoxedUint, Pss, PublicKey};
use sha2::{Digest, Sha256};

pub const NONCE: usize = 12;
pub const TAG: usize = 16;

pub fn random(buffer: &mut [u8]) {
    // Without secure random numbers nothing here is safe, so stop instead of going on.
    getrandom::fill(buffer).expect("no random numbers");
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

/// An AES-256-GCM key.
pub struct Key(Aes256Gcm);

impl Key {
    pub fn new(secret: &[u8; 32]) -> Self {
        Self(Aes256Gcm::new(secret.into()))
    }

    /// Returns nonce + ciphertext + tag. The label isn't sent, but the other side needs the same one.
    pub fn seal(&self, plain: &[u8], label: &[u8]) -> Vec<u8> {
        let mut nonce = [0; NONCE];
        random(&mut nonce);
        let sealed = self.0.encrypt(&Nonce::from(nonce), Payload { msg: plain, aad: label }).expect("encryption failed");
        [&nonce[..], &sealed].concat()
    }

    /// None if the data was made with another key or label, or was changed on the way.
    pub fn open(&self, data: &[u8], label: &[u8]) -> Option<Vec<u8>> {
        if data.len() < NONCE + TAG {
            return None;
        }
        let (nonce, rest) = data.split_first_chunk::<NONCE>()?;
        self.0.decrypt(&Nonce::from(*nonce), Payload { msg: rest, aad: label }).ok()
    }
}

/// Whether this RSA key signed the hash, with PSS and SHA-256. The key is only its modulus, because practically
/// every key has the same exponent.
pub fn is_signed(modulus: &[u8], hash: &[u8; 32], signature: &[u8]) -> bool {
    let key = PublicKey::new(BoxedUint::from_be_slice_vartime(modulus), BoxedUint::from(65_537u64));
    key.is_ok_and(|key| Pss::<Sha256>::new_with_salt(32).verify(&key, hash, signature).is_ok())
}

/// A key that only lives for one test: its modulus, and a function that signs a hash with it.
#[cfg(test)]
pub fn test_signer() -> (Vec<u8>, impl Fn(&[u8; 32]) -> Vec<u8>) {
    use rsa::traits::PublicKeyParts;
    let key = rsa::PrivateKey::new(&mut rsa::rand_core::UnwrapErr(getrandom::SysRng), 2048).unwrap();
    let modulus = key.n().to_be_bytes_trimmed_vartime().to_vec();
    (modulus, move |hash| key.pss_sign_prehash_with_rng::<Sha256, _>(&mut getrandom::SysRng, hash).unwrap())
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
}
