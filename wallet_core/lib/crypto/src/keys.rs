use std::error::Error;
use std::hash::Hash;

use aes_gcm::AeadCore;
use aes_gcm::Aes256Gcm;
use aes_gcm::aead::Aead;
use aes_gcm::aead::Generate;
use aes_gcm::aead::Nonce;
use aes_gcm::aead::array::typenum::Unsigned;
use derive_more::AsRef;
use derive_more::From;
use derive_more::Into;
use nutype::nutype;
use p256::ecdsa::Signature;
use p256::ecdsa::VerifyingKey;
use rsa::traits::PublicKeyParts;
use serde::Deserialize;
use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum PublicKeyError {
    #[error("invalid RSA key size: {0}")]
    UnsupportedRsaKeySize(#[source] RsaMin2048PublicKeyError),
}

#[nutype(derive(Debug, Clone, AsRef, TryFrom, Into, PartialEq, Eq, Hash, Serialize, Deserialize), validate(predicate = |k| k.size() >= 256))]
struct RsaMin2048PublicKey(rsa::PublicKey);

// The bp256 and bp384 crates do not provide these aliases, unlike p256 and p384.
pub type BrainpoolP256VerifyingKey = ecdsa::VerifyingKey<bp256::BrainpoolP256r1>;
pub type BrainpoolP384VerifyingKey = ecdsa::VerifyingKey<bp384::BrainpoolP384r1>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PublicKey {
    // ECDSA keys, named in line with [RFC9864](https://datatracker.ietf.org/doc/rfc9864/)
    ESP256(p256::ecdsa::VerifyingKey),
    ESP384(p384::ecdsa::VerifyingKey),
    ESB256(BrainpoolP256VerifyingKey),
    ESB384(BrainpoolP384VerifyingKey),

    // RSA key
    RSA(RsaMin2048PublicKey),
}

#[derive(Debug, Clone)]
pub enum PublicKeyRef<'a> {
    // ECDSA keys, named in line with [RFC9864](https://datatracker.ietf.org/doc/rfc9864/)
    ESP256(&'a p256::ecdsa::VerifyingKey),
    ESP384(&'a p384::ecdsa::VerifyingKey),
    ESB256(&'a BrainpoolP256VerifyingKey),
    ESB384(&'a BrainpoolP384VerifyingKey),

    // RSA key
    RSA(&'a RsaMin2048PublicKey),
}

impl<'a> From<&'a PublicKey> for PublicKeyRef<'a> {
    fn from(key: &'a PublicKey) -> Self {
        match key {
            PublicKey::ESP256(verifying_key) => PublicKeyRef::ESP256(verifying_key),
            PublicKey::ESP384(verifying_key) => PublicKeyRef::ESP384(verifying_key),
            PublicKey::ESB256(verifying_key) => PublicKeyRef::ESB256(verifying_key),
            PublicKey::ESB384(verifying_key) => PublicKeyRef::ESB384(verifying_key),
            PublicKey::RSA(rsa_public_key) => PublicKeyRef::RSA(rsa_public_key),
        }
    }
}

pub trait AsPublicKeyRef {
    fn as_public_key_ref<'a>(&'a self) -> PublicKeyRef<'a>;
}

impl AsPublicKeyRef for PublicKey {
    fn as_public_key_ref<'a>(&'a self) -> PublicKeyRef<'a> {
        self.into()
    }
}

impl AsPublicKeyRef for &PublicKey {
    fn as_public_key_ref<'a>(&'a self) -> PublicKeyRef<'a> {
        (*self).into()
    }
}

impl<'a> AsPublicKeyRef for PublicKeyRef<'a> {
    fn as_public_key_ref<'b>(&'b self) -> PublicKeyRef<'b> {
        self.clone()
    }
}

impl AsPublicKeyRef for p256::ecdsa::VerifyingKey {
    fn as_public_key_ref<'a>(&'a self) -> PublicKeyRef<'a> {
        self.into()
    }
}

impl Hash for PublicKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            PublicKey::ESP256(verifying_key) => verifying_key.to_sec1_bytes().hash(state),
            PublicKey::ESP384(verifying_key) => verifying_key.to_sec1_bytes().hash(state),
            PublicKey::ESB256(verifying_key) => verifying_key.to_sec1_bytes().hash(state),
            PublicKey::ESB384(verifying_key) => verifying_key.to_sec1_bytes().hash(state),
            PublicKey::RSA(rsa_public_key) => rsa_public_key.as_ref().hash(state),
        }
    }
}

impl From<p256::ecdsa::VerifyingKey> for PublicKey {
    fn from(key: p256::ecdsa::VerifyingKey) -> Self {
        Self::ESP256(key)
    }
}

impl<'a> From<&'a p256::ecdsa::VerifyingKey> for PublicKeyRef<'a> {
    fn from(key: &'a p256::ecdsa::VerifyingKey) -> Self {
        Self::ESP256(key)
    }
}

impl From<p384::ecdsa::VerifyingKey> for PublicKey {
    fn from(key: p384::ecdsa::VerifyingKey) -> Self {
        Self::ESP384(key)
    }
}

impl<'a> From<&'a p384::ecdsa::VerifyingKey> for PublicKeyRef<'a> {
    fn from(key: &'a p384::ecdsa::VerifyingKey) -> Self {
        Self::ESP384(key)
    }
}

impl From<BrainpoolP256VerifyingKey> for PublicKey {
    fn from(key: BrainpoolP256VerifyingKey) -> Self {
        Self::ESB256(key)
    }
}

impl<'a> From<&'a BrainpoolP256VerifyingKey> for PublicKeyRef<'a> {
    fn from(key: &'a BrainpoolP256VerifyingKey) -> Self {
        Self::ESB256(key)
    }
}

impl From<BrainpoolP384VerifyingKey> for PublicKey {
    fn from(key: BrainpoolP384VerifyingKey) -> Self {
        Self::ESB384(key)
    }
}

impl<'a> From<&'a BrainpoolP384VerifyingKey> for PublicKeyRef<'a> {
    fn from(key: &'a BrainpoolP384VerifyingKey) -> Self {
        Self::ESB384(key)
    }
}

impl TryFrom<rsa::PublicKey> for PublicKey {
    type Error = PublicKeyError;

    fn try_from(key: rsa::PublicKey) -> Result<Self, Self::Error> {
        RsaMin2048PublicKey::try_from(key)
            .map_err(PublicKeyError::UnsupportedRsaKeySize)
            .map(Self::RSA)
    }
}

#[trait_variant::make(EcdsaKeySend: Send)]
pub trait EcdsaKey {
    type Error: Error + Send + Sync + 'static;

    async fn verifying_key(&self) -> Result<VerifyingKey, Self::Error>;

    /// Attempt to sign the given message, returning a digital signature on
    /// success, or an error if something went wrong.
    ///
    /// The main intended use case for signing errors is when communicating
    /// with external signers, e.g. cloud KMS, HSMs, or other hardware tokens.
    async fn try_sign(&self, msg: &[u8]) -> Result<Signature, Self::Error>;
}

/// Contract for ECDSA private keys which are short-lived and deterministically derived from a PIN.
pub trait EphemeralEcdsaKey: EcdsaKey {}

/// Contract for ECDSA private keys that are stored in some form of secure hardware from which they cannot be extracted,
/// e.g., a HSM, Android's TEE/StrongBox, or Apple's SE.
pub trait SecureEcdsaKey: EcdsaKey {}

// The `SigningKey` is an `EcdsaKey` but not a `SecureEcdsaKey` (except in mock/tests).
impl EcdsaKeySend for p256::ecdsa::SigningKey {
    type Error = p256::ecdsa::Error;

    async fn verifying_key(&self) -> Result<VerifyingKey, Self::Error> {
        Ok(*self.verifying_key())
    }

    async fn try_sign(&self, msg: &[u8]) -> Result<Signature, Self::Error> {
        p256::ecdsa::signature::Signer::try_sign(self, msg)
    }
}

#[trait_variant::make(Send)]
pub trait EncryptionKey {
    type Error: Error + Send + Sync + 'static;

    async fn encrypt(&self, msg: &[u8]) -> Result<Vec<u8>, Self::Error>;
    async fn decrypt(&self, msg: &[u8]) -> Result<Vec<u8>, Self::Error>;
}

/// Contract for encryption keys suitable for use in the wallet, e.g. for securely storing the database key.
/// Should be sufficiently secured e.g. through Android's TEE/StrongBox or Apple's SE.
pub trait SecureEncryptionKey: EncryptionKey {}

// `Aes256Gcm` is an `EncryptionKey` but not a `SecureEncryptionKey` (except in mock/tests).
impl EncryptionKey for Aes256Gcm {
    type Error = aes_gcm::Error;

    async fn encrypt(&self, msg: &[u8]) -> Result<Vec<u8>, Self::Error> {
        // Generate a random 96-bit nonce, unique per message
        let nonce = Nonce::<Aes256Gcm>::generate();

        // Encrypt the provided message
        let encrypted_msg = <Aes256Gcm as Aead>::encrypt(self, &nonce, msg)?;

        // concatenate nonce with encrypted payload
        let result = nonce.into_iter().chain(encrypted_msg).collect();

        Ok(result)
    }

    async fn decrypt(&self, msg: &[u8]) -> Result<Vec<u8>, Self::Error> {
        // Same size as the nonce generated in `encrypt()`
        const NONCE_SIZE: usize = <Aes256Gcm as AeadCore>::NonceSize::USIZE;

        // Re-create the nonce from the first `NONCE_SIZE` bytes
        // A message that is too short to contain a nonce cannot be valid ciphertext
        let (nonce, ciphertext) = msg.split_first_chunk::<NONCE_SIZE>().ok_or(aes_gcm::Error)?;
        let nonce = Nonce::<Aes256Gcm>::from(*nonce);

        // Decrypt the provided message with the retrieved nonce
        <Aes256Gcm as Aead>::decrypt(self, &nonce, ciphertext)
    }
}

pub trait WithVerifyingKey {
    type Error: Error + Send + Sync + 'static;

    async fn verifying_key(&self) -> Result<VerifyingKey, Self::Error>;
}

impl<T: EcdsaKey> WithVerifyingKey for T {
    type Error = T::Error;

    async fn verifying_key(&self) -> Result<VerifyingKey, Self::Error> {
        self.verifying_key().await
    }
}

/// Contract for ECDSA private keys suitable for credentials.
/// Should be sufficiently secured e.g. through a HSM, or Android's TEE/StrongBox or Apple's SE.
pub trait CredentialEcdsaKey: WithVerifyingKey {
    // from WithVerifyingKey: verifying_key()
}

/// A newtype around `Vec<u8>` that represent an assertion generated by Apple AppAttest.
/// It is to be treated as opaque bytes until received by the server.
#[derive(Debug, Clone, From, Into, AsRef, Serialize, Deserialize)]
#[as_ref(forward)]
pub struct AppleAssertion(Vec<u8>);

#[cfg(any(test, feature = "test"))]
mod mock_secure_keys {
    use aes_gcm::Aes256Gcm;
    use p256::ecdsa::SigningKey;

    use super::EphemeralEcdsaKey;
    use super::SecureEcdsaKey;
    use super::SecureEncryptionKey;

    impl EphemeralEcdsaKey for SigningKey {}
    impl SecureEcdsaKey for SigningKey {}

    impl SecureEncryptionKey for Aes256Gcm {}
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::collections::hash_map::DefaultHasher;
    use std::hash::Hash;
    use std::hash::Hasher;

    use ecdsa::elliptic_curve::Generate;
    use rsa::pkcs8::DecodePrivateKey;
    use rstest::rstest;

    use crate::keys::PublicKey;
    use crate::keys::PublicKeyError;

    fn hash(key: &PublicKey) -> u64 {
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        hasher.finish()
    }

    // The Hash-Eq contract: k1 == k2 implies hash(k1) == hash(k2).
    #[rstest]
    #[case::p256(PublicKey::ESP256(*p256::ecdsa::SigningKey::generate().verifying_key()))]
    #[case::p384(PublicKey::ESP384(*p384::ecdsa::SigningKey::generate().verifying_key()))]
    #[case::brainpool_p256(PublicKey::ESB256(*ecdsa::SigningKey::<bp256::BrainpoolP256r1>::generate().verifying_key()))]
    #[case::brainpool_p384(PublicKey::ESB384(*ecdsa::SigningKey::<bp384::BrainpoolP384r1>::generate().verifying_key()))]
    #[case::rsa2048(PublicKey::try_from(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa2048.pem")).unwrap().to_public_key()).unwrap())]
    #[case::rsa3072(PublicKey::try_from(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa3072.pem")).unwrap().to_public_key()).unwrap())]
    #[case::rsa4096(PublicKey::try_from(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa4096.pem")).unwrap().to_public_key()).unwrap())]
    fn hash_eq_contract(#[case] key: PublicKey) {
        assert_eq!(key, key.clone());
        assert_eq!(hash(&key), hash(&key.clone()));
    }

    #[rstest]
    #[case::p256_p384(
        PublicKey::from(*p256::ecdsa::SigningKey::generate().verifying_key()),
        PublicKey::from(*p384::ecdsa::SigningKey::generate().verifying_key())
    )]
    #[case::p256_brainpool_p256(
        PublicKey::from(*p256::ecdsa::SigningKey::generate().verifying_key()),
        PublicKey::from(*ecdsa::SigningKey::<bp256::BrainpoolP256r1>::generate().verifying_key())
    )]
    #[case::p384_brainpool_p384(
        PublicKey::from(*p384::ecdsa::SigningKey::generate().verifying_key()),
        PublicKey::from(*ecdsa::SigningKey::<bp384::BrainpoolP384r1>::generate().verifying_key())
    )]
    #[case::brainpool_p256_brainpool_p384(
        PublicKey::from(*ecdsa::SigningKey::<bp256::BrainpoolP256r1>::generate().verifying_key()),
        PublicKey::from(*ecdsa::SigningKey::<bp384::BrainpoolP384r1>::generate().verifying_key())
    )]
    fn different_ecdsa_variants_are_not_equal(#[case] key: PublicKey, #[case] other_key: PublicKey) {
        assert_ne!(key, other_key);
        assert_ne!(hash(&key), hash(&other_key));
    }

    #[test]
    fn reject_rsa_1024_key() {
        let rsa_public_key = rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa1024.pem"))
            .unwrap()
            .to_public_key();

        let err = PublicKey::try_from(rsa_public_key).unwrap_err();
        assert_matches!(err, PublicKeyError::UnsupportedRsaKeySize(_))
    }

    #[test]
    fn different_rsa_keys_are_not_equal() {
        let rsa2048_key = PublicKey::RSA(
            rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa2048.pem"))
                .unwrap()
                .to_public_key()
                .try_into()
                .unwrap(),
        );
        let rsa4096_key = PublicKey::RSA(
            rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa4096.pem"))
                .unwrap()
                .to_public_key()
                .try_into()
                .unwrap(),
        );
        assert_ne!(rsa2048_key, rsa4096_key);
        assert_ne!(hash(&rsa2048_key), hash(&rsa4096_key));
    }
}
