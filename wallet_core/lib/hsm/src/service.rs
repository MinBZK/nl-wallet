use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::Duration;

use crypto::aes_siv::AesSivBackend;
use crypto::aes_siv::AesSivError;
use crypto::aes_siv::AesSivKey;
use crypto::aes_siv::AesSivKeysEqualError;
use crypto::aes_siv::aes_siv_decrypt;
use crypto::aes_siv::aes_siv_encrypt;
use crypto::p256_der::verifying_key_sha256;
use crypto::utils::random_bytes;
use crypto::utils::sha256;
use cryptoki::mechanism::Mechanism;
use cryptoki::mechanism::MechanismType;
use cryptoki::mechanism::aead::GcmParams;
use cryptoki::mechanism::vendor_defined::VendorDefinedMechanism;
use cryptoki::object::Attribute;
use cryptoki::object::AttributeType;
use cryptoki::object::KeyType;
use cryptoki::object::ObjectClass;
use cryptoki::object::ObjectHandle;
use cryptoki_sys::CK_AES_CTR_PARAMS;
use derive_more::AsRef;
use measure::measure;
use p256::NistP256;
use p256::ecdsa::Signature;
use p256::ecdsa::VerifyingKey;
use p256::pkcs8::AssociatedOid;
use r2d2_cryptoki::PooledSession;
use sec1::EcParameters;
use sec1::der::Decode;
use sec1::der::Encode;
use sec1::der::asn1::OctetStringRef;
use utils::spawn;
use utils::vec_at_least;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use zeroize::Zeroizing;

use crate::finalize::Pkcs11FinalizePool;
use crate::model::AesSivKeyIdentifiers;
use crate::model::Hsm;
use crate::model::encrypted::Encrypted;
use crate::model::encrypted::InitializationVector;
use crate::model::encrypted::SivEncrypted;
use crate::model::wrapped_key::WrappedKey;
use crate::settings;

#[derive(Debug, thiserror::Error, strum::IntoStaticStr)]
pub enum HsmError {
    #[error("pkcs11 error: {0}")]
    Pkcs11(#[from] cryptoki::error::Error),

    #[error("r2d2 error: {0}")]
    R2d2(#[from] r2d2_cryptoki::r2d2::Error),

    #[error("sec1 error: {0}")]
    Sec1(#[source] Box<sec1::der::Error>),

    #[error("no initialized slot available")]
    NoInitializedSlotAvailable,

    #[error("p256 error: {0}")]
    P256(#[from] p256::ecdsa::Error),

    #[error("attribute not found: '{0}'")]
    AttributeNotFound(String),

    #[error("key not found: '{0}'")]
    KeyNotFound(String),

    #[error("CMAC has wrong length: expected {expected}, got {actual}")]
    IncorrectCmacLength { expected: usize, actual: usize },

    #[error("AES-SIV error: {0}")]
    AesSiv(#[source] AesSivError),

    #[error("AES-SIV keys resolve to the same key: {0}")]
    AesSivKeysEqual(#[source] AesSivKeysEqualError),

    #[cfg(feature = "test")]
    #[error("hmac error: {0}")]
    Hmac(#[from] hmac::digest::MacError),
}

#[cfg(feature = "test")]
impl HsmError {
    /// Returns `true` if this error, as returned by [`Pkcs11Hsm::import_aes_key()`], means that the
    /// token refuses to accept externally supplied key material at all. It returns `false` for all
    /// other errors, e.g. when the token does support key import but this particular call was
    /// malformed.
    ///
    /// Importing a key is only ever done to run known-answer tests, and production HSMs commonly
    /// forbid it by policy, so `true` means "skip these tests" rather than "something went wrong".
    pub fn is_key_import_unsupported(&self) -> bool {
        use cryptoki::error::Error;
        use cryptoki::error::RvError;

        matches!(
            self,
            HsmError::Pkcs11(Error::Pkcs11(
                RvError::ActionProhibited
                    | RvError::AttributeReadOnly
                    | RvError::FunctionNotSupported
                    | RvError::TemplateInconsistent,
                _,
            ))
        )
    }
}

type Result<T> = std::result::Result<T, HsmError>;

/// SecretKeyHandle that wraps ObjectHandle for secret keys
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SecretKeyHandle(ObjectHandle);

/// PrivateKeyHandle that wraps ObjectHandle for private keys
#[derive(Clone, Copy)]
pub struct PrivateKeyHandle(ObjectHandle);

/// PublicKeyHandle that wraps ObjectHandle for public keys
#[derive(Clone, Copy)]
pub struct PublicKeyHandle(ObjectHandle);

pub trait KeyHandle: Copy + Send + 'static {
    fn to_object_handle(self) -> ObjectHandle;
}

impl KeyHandle for SecretKeyHandle {
    fn to_object_handle(self) -> ObjectHandle {
        self.0
    }
}

impl KeyHandle for PrivateKeyHandle {
    fn to_object_handle(self) -> ObjectHandle {
        self.0
    }
}

impl KeyHandle for PublicKeyHandle {
    fn to_object_handle(self) -> ObjectHandle {
        self.0
    }
}

pub trait SignVerifyKeyHandle: KeyHandle {
    fn mechanism() -> Mechanism<'static>;
}

impl SignVerifyKeyHandle for SecretKeyHandle {
    fn mechanism() -> Mechanism<'static> {
        Mechanism::Sha256Hmac
    }
}

impl SignVerifyKeyHandle for PrivateKeyHandle {
    fn mechanism() -> Mechanism<'static> {
        Mechanism::Ecdsa
    }
}

const AES_AUTHENTICATION_TAG_BITS: u64 = 128;
pub const AES_BLOCK_SIZE: usize = 16;
const AES_CTR_COUNTER_BITS: u64 = (AES_BLOCK_SIZE * 8) as u64;
const AES_GCM_IV_BYTES_SIZE: usize = 12;

static P256_EC_PARAMS: LazyLock<Vec<u8>> = LazyLock::new(|| {
    EcParameters::NamedCurve(NistP256::OID)
        .to_der()
        .expect("P-256 named curve OID should encode to DER")
});

#[derive(Clone, Copy)]
enum HandleType {
    Secret,
    Public,
    Private,
}

impl HandleType {
    fn to_object_class(self) -> ObjectClass {
        match self {
            HandleType::Secret => ObjectClass::SECRET_KEY,
            HandleType::Public => ObjectClass::PUBLIC_KEY,
            HandleType::Private => ObjectClass::PRIVATE_KEY,
        }
    }
}

pub(crate) trait Pkcs11Client {
    async fn get_secret_key_handle(&self, identifier: &str) -> Result<SecretKeyHandle>;
    async fn get_private_key_handle(&self, identifier: &str) -> Result<PrivateKeyHandle>;
    async fn get_public_key_handle(&self, identifier: &str) -> Result<PublicKeyHandle>;
    async fn get_verifying_key(&self, public_key_handle: PublicKeyHandle) -> Result<VerifyingKey>;
    async fn sign<KH: SignVerifyKeyHandle>(&self, key_handle: &KH, data: &[u8]) -> Result<Vec<u8>>;
    async fn verify<KH: SignVerifyKeyHandle>(&self, key_handle: &KH, data: &[u8], signature: Vec<u8>) -> Result<()>;
    async fn encrypt_gcm(&self, key_handle: &SecretKeyHandle, data: Vec<u8>)
    -> Result<(Vec<u8>, InitializationVector)>;
    async fn decrypt_gcm(
        &self,
        key_handle: &SecretKeyHandle,
        iv: InitializationVector,
        encrypted_data: Vec<u8>,
    ) -> Result<Vec<u8>>;
}

#[cfg(feature = "test")]
pub mod test {
    use cryptoki::mechanism::Mechanism;
    use cryptoki::object::Attribute;
    use cryptoki::object::KeyType;
    use utils::spawn;

    use super::P256_EC_PARAMS;
    use super::Pkcs11Client;
    use super::Pkcs11Hsm;
    use super::PrivateKeyHandle;
    use super::PublicKeyHandle;
    use super::Result;
    use super::SecretKeyHandle;
    use crate::model::test::TestHsm;

    #[derive(Debug, Clone, Copy)]
    pub enum AesKeyUsage {
        Encrypt,
        Cmac,
    }

    impl AesKeyUsage {
        pub(super) fn attribute(self) -> Attribute {
            match self {
                AesKeyUsage::Encrypt => Attribute::Encrypt(true),
                AesKeyUsage::Cmac => Attribute::Sign(true),
            }
        }
    }

    pub(crate) trait TestPkcs11Client: Pkcs11Client {
        async fn generate_aes_key(&self, identifier: &str, usage: AesKeyUsage) -> Result<SecretKeyHandle>;
        async fn generate_generic_secret_key(&self, identifier: &str) -> Result<SecretKeyHandle>;
        async fn generate_signing_key_pair(&self, identifier: &str) -> Result<(PublicKeyHandle, PrivateKeyHandle)>;
    }

    impl TestHsm for Pkcs11Hsm {
        async fn generate_generic_secret_key(&self, identifier: &str) -> std::result::Result<(), Self::Error> {
            TestPkcs11Client::generate_generic_secret_key(self, identifier)
                .await
                .map(|_| ())
        }

        async fn generate_aes_key(&self, identifier: &str, usage: AesKeyUsage) -> std::result::Result<(), Self::Error> {
            TestPkcs11Client::generate_aes_key(self, identifier, usage)
                .await
                .map(|_| ())
        }

        async fn generate_signing_key_pair(&self, identifier: &str) -> std::result::Result<(), Self::Error> {
            TestPkcs11Client::generate_signing_key_pair(self, identifier)
                .await
                .map(|_| ())
        }
    }

    impl TestPkcs11Client for Pkcs11Hsm {
        async fn generate_generic_secret_key(&self, identifier: &str) -> Result<SecretKeyHandle> {
            let pool = self.pool.clone();
            let identifier = String::from(identifier);

            spawn::blocking(move || {
                let session = pool.get()?;

                let key_template = &[
                    Attribute::Token(false),
                    Attribute::Private(true),
                    Attribute::Sensitive(true),
                    Attribute::Sign(true),
                    Attribute::KeyType(KeyType::GENERIC_SECRET),
                    Attribute::ValueLen(32.into()),
                    Attribute::Label(identifier.clone().into()),
                ];

                let object_handle = session.generate_key(&Mechanism::GenericSecretKeyGen, key_template)?;

                Ok(SecretKeyHandle(object_handle))
            })
            .await
        }

        async fn generate_aes_key(&self, identifier: &str, usage: AesKeyUsage) -> Result<SecretKeyHandle> {
            let pool = self.pool.clone();
            let identifier = String::from(identifier);

            spawn::blocking(move || {
                let session = pool.get()?;

                let key_template = &[
                    usage.attribute(),
                    Attribute::Token(false),
                    Attribute::Private(true),
                    Attribute::Sensitive(true),
                    Attribute::Extractable(false),
                    Attribute::KeyType(KeyType::AES),
                    Attribute::ValueLen(32.into()),
                    Attribute::Label(identifier.clone().into()),
                ];

                let object_handle = session.generate_key(&Mechanism::AesKeyGen, key_template)?;

                Ok(SecretKeyHandle(object_handle))
            })
            .await
        }

        async fn generate_signing_key_pair(&self, identifier: &str) -> Result<(PublicKeyHandle, PrivateKeyHandle)> {
            let pool = self.pool.clone();
            let identifier = String::from(identifier);

            spawn::blocking(move || {
                let session = pool.get()?;

                let pub_key_template = &[
                    Attribute::EcParams(P256_EC_PARAMS.to_owned()),
                    Attribute::Token(false),
                    Attribute::Private(true),
                    Attribute::Label(identifier.clone().into()),
                ];
                let priv_key_template = &[
                    Attribute::Token(false),
                    Attribute::Private(true),
                    Attribute::Sensitive(true),
                    Attribute::Extractable(false),
                    Attribute::Derive(false),
                    Attribute::Sign(true),
                    Attribute::Label(identifier.into()),
                ];

                let (public_handle, private_handle) =
                    session.generate_key_pair(&Mechanism::EccKeyPairGen, pub_key_template, priv_key_template)?;

                Ok((PublicKeyHandle(public_handle), PrivateKeyHandle(private_handle)))
            })
            .await
        }
    }
}

#[derive(Clone, AsRef)]
pub struct Pkcs11Hsm {
    pool: Pkcs11FinalizePool,
}

impl Pkcs11Hsm {
    pub fn new(
        library_path: PathBuf,
        user_pin: String,
        max_sessions: u8,
        max_session_lifetime: Duration,
    ) -> Result<Self> {
        let pool = Pkcs11FinalizePool::new(library_path, user_pin, |builder| {
            builder
                .max_size(max_sessions.into())
                .max_lifetime(Some(max_session_lifetime))
                // This makes a pkcs11 call every time a connection is check out of the pool and should be evaluated in
                // a future performance test.
                .test_on_check_out(true)
        })?;

        LazyLock::force(&P256_EC_PARAMS);

        Ok(Self { pool })
    }

    pub fn from_settings(settings: settings::Hsm) -> Result<Self> {
        Pkcs11Hsm::new(
            settings.library_path,
            settings.user_pin,
            settings.max_sessions,
            settings.max_session_lifetime,
        )
    }

    /// Runs `operation` on a blocking thread, with one session from the pool. Everything that has to happen in the
    /// same session, such as looking up a key and then using it, belongs in a single call.
    ///
    /// The session is handed over by value, so that `operation` can keep it for cleanup that outlives the call.
    ///
    /// Note: This passes on the future of the blocking task instead of awaiting it, which saves a state machine per
    /// caller.
    pub(crate) fn with_session<T, F>(&self, operation: F) -> impl Future<Output = Result<T>> + use<T, F>
    where
        T: Send + 'static,
        F: FnOnce(Pkcs11Session) -> Result<T> + Send + 'static,
    {
        let pool = self.pool.clone();

        spawn::blocking(move || {
            let session = Pkcs11Session(pool.get()?);
            operation(session)
        })
    }

    async fn get_key_handle(&self, identifier: &str, handle_type: HandleType) -> Result<ObjectHandle> {
        let identifier = String::from(identifier);

        self.with_session(move |session| session.find_key(identifier, handle_type))
            .await
    }

    async fn generate_wrapped_key(&self, wrapping_key_identifier: &str) -> Result<WrappedKey> {
        let wrapping_key_identifier = wrapping_key_identifier.to_owned();

        self.with_session(move |session| {
            let wrapping_key = session.find_key(wrapping_key_identifier, HandleType::Secret)?;
            let (public_key, private_key) = session.generate_session_signing_key_pair()?;

            let result = session.read_verifying_key(public_key).and_then(|verifying_key| {
                let wrapped_private_key =
                    session
                        .0
                        .wrap_key(&Mechanism::AesKeyWrapPad, wrapping_key, private_key.to_object_handle())?;
                Ok(WrappedKey::new(wrapped_private_key, verifying_key))
            });

            // Delete the key pair again without waiting for that to complete
            tokio::task::spawn_blocking(move || {
                if let Err(err) = session.0.destroy_object(private_key.to_object_handle()) {
                    tracing::warn!("failed to delete private key: {err:?}");
                }
                if let Err(err) = session.0.destroy_object(public_key.to_object_handle()) {
                    tracing::warn!("failed to delete public key: {err:?}");
                }
            });

            result
        })
        .await
    }
}

/// A PKCS#11 session, with the synchronous operations that can be performed on it. Use
/// [`Pkcs11Hsm::with_session()`] to get one.
///
/// For now this only holds the key lookup and what the wrapped key and AES-SIV operations need. The other
/// operations still take a session from the pool per call, through [`Pkcs11Client`], and key handles are not
/// tied to their session yet.
pub(crate) struct Pkcs11Session(PooledSession);

impl Pkcs11Session {
    fn find_key(&self, identifier: String, handle_type: HandleType) -> Result<ObjectHandle> {
        self.0
            .find_objects(&[
                Attribute::Class(handle_type.to_object_class()),
                Attribute::Label(identifier.clone().into()),
            ])?
            .first()
            .copied()
            .ok_or(HsmError::KeyNotFound(identifier))
    }

    fn find_aes_siv_key(&self, key: AesSivKeyIdentifiers) -> Result<AesSivKey<SecretKeyHandle, SecretKeyHandle>> {
        let mac_key = SecretKeyHandle(self.find_key(key.mac_key, HandleType::Secret)?);
        let encryption_key = SecretKeyHandle(self.find_key(key.encryption_key, HandleType::Secret)?);

        AesSivKey::try_new(mac_key, encryption_key).map_err(HsmError::AesSivKeysEqual)
    }

    /// Generates an ephemeral P-256 key pair as session objects, for wrapping. The private key is extractable, so
    /// that it can be wrapped, but cannot be used for signing directly.
    fn generate_session_signing_key_pair(&self) -> Result<(PublicKeyHandle, PrivateKeyHandle)> {
        let pub_key_template = &[
            Attribute::EcParams(P256_EC_PARAMS.to_owned()),
            Attribute::Token(false),
            Attribute::Private(true),
        ];
        let priv_key_template = &[
            Attribute::Token(false),
            Attribute::Private(true),
            Attribute::Extractable(true),
            Attribute::Derive(false),
            Attribute::Sign(false),
        ];

        let (public_handle, private_handle) =
            self.0
                .generate_key_pair(&Mechanism::EccKeyPairGen, pub_key_template, priv_key_template)?;

        Ok((PublicKeyHandle(public_handle), PrivateKeyHandle(private_handle)))
    }

    fn read_verifying_key(&self, public_key: PublicKeyHandle) -> Result<VerifyingKey> {
        let attr = self
            .0
            .get_attributes(public_key.to_object_handle(), &[AttributeType::EcPoint])?
            .first()
            .cloned()
            .ok_or(HsmError::AttributeNotFound(AttributeType::EcPoint.to_string()))?;

        match attr {
            Attribute::EcPoint(ec_point) => {
                let octet_string =
                    <&OctetStringRef>::from_der(&ec_point).map_err(|error| HsmError::Sec1(Box::new(error)))?;
                let public_key = VerifyingKey::from_sec1_bytes(octet_string.as_bytes())?;
                Ok(public_key)
            }
            _ => Err(HsmError::AttributeNotFound(AttributeType::EcPoint.to_string())),
        }
    }

    /// AES-CTR-256, starting from `counter_block`. Note that AES-CTR is symmetric, so this one function serves
    /// for both encryption and decryption.
    pub(crate) fn encrypt_ctr(
        &self,
        key_handle: SecretKeyHandle,
        counter_block: [u8; AES_BLOCK_SIZE],
        data: &[u8],
    ) -> Result<Vec<u8>> {
        let params = CK_AES_CTR_PARAMS {
            ulCounterBits: AES_CTR_COUNTER_BITS,
            cb: counter_block, // the initial counter block
        };

        // `cryptoki` has no `Mechanism` variant for AES-CTR, so the parameters are passed
        // through `VendorDefinedMechanism`. Despite its name it pairs any mechanism type with
        // any parameter struct, by passing a raw pointer to `params`.
        //
        // This is essentially an untyped escape hatch, passing a struct from the `cryptoki_sys` package to
        // a `cryptoki` API.
        let mechanism = Mechanism::VendorDefined(VendorDefinedMechanism::new(MechanismType::AES_CTR, Some(&params)));

        let encrypted_data = self.0.encrypt(&mechanism, key_handle.to_object_handle(), data)?;
        Ok(encrypted_data)
    }

    pub(crate) fn cmac(&self, key_handle: SecretKeyHandle, data: &[u8]) -> Result<[u8; AES_BLOCK_SIZE]> {
        let cmac = self.0.sign(&Mechanism::AesCMac, key_handle.to_object_handle(), data)?;

        cmac.try_into().map_err(|cmac: Vec<u8>| HsmError::IncorrectCmacLength {
            expected: AES_BLOCK_SIZE,
            actual: cmac.len(),
        })
    }
}

impl AesSivBackend for Pkcs11Session {
    type Error = HsmError;

    type MacKey = SecretKeyHandle;
    type EncryptionKey = SecretKeyHandle;

    fn aes_cmac(&self, key: &Self::MacKey, input: &[u8]) -> Result<[u8; AES_BLOCK_SIZE]> {
        self.cmac(*key, input)
    }

    fn aes_ctr(&self, key: &Self::EncryptionKey, counter_block: [u8; AES_BLOCK_SIZE], input: &[u8]) -> Result<Vec<u8>> {
        self.encrypt_ctr(*key, counter_block, input)
    }
}

impl Hsm for Pkcs11Hsm {
    type Error = HsmError;

    #[measure(name = "nlwallet_pkcs11_operations", "service" => "pkcs11")]
    async fn generate_wrapped_keys(
        &self,
        wrapping_key_identifier: &str,
        count: NonZeroUsize,
    ) -> Result<VecNonEmpty<(String, WrappedKey)>> {
        vec_at_least::try_join_all(vec_at_least::repeat_n((), count).map(|()| async move {
            let wrapped = self.generate_wrapped_key(wrapping_key_identifier).await?;
            Ok((verifying_key_sha256(wrapped.public_key()), wrapped))
        }))
        .await
    }

    #[measure(name = "nlwallet_pkcs11_operations", "service" => "pkcs11")]
    async fn sign_wrapped(
        &self,
        wrapping_key_identifier: &str,
        wrapped_key: WrappedKey,
        prehashed_data: [u8; 32],
    ) -> Result<Signature> {
        let wrapping_key_identifier = String::from(wrapping_key_identifier);

        self.with_session(move |session| {
            let wrapping_key_handle = session.find_key(wrapping_key_identifier, HandleType::Secret)?;

            let unwrapped_key = session.0.unwrap_key(
                &Mechanism::AesKeyWrapPad,
                wrapping_key_handle,
                wrapped_key.wrapped_private_key(),
                &[
                    Attribute::KeyType(KeyType::EC),
                    Attribute::Token(false),
                    Attribute::Private(true),
                    Attribute::Class(ObjectClass::PRIVATE_KEY),
                ],
            )?;

            let signature_result = session.0.sign(&Mechanism::Ecdsa, unwrapped_key, &prehashed_data);

            // Delete the unwrapped key again without waiting for that to complete
            tokio::task::spawn_blocking(move || {
                if let Err(err) = session.0.destroy_object(unwrapped_key) {
                    tracing::warn!("failed to delete private key: {err:?}");
                }
            });

            Signature::from_slice(&signature_result?).map_err(HsmError::from)
        })
        .await
    }

    async fn get_verifying_key(&self, identifier: &str) -> Result<VerifyingKey> {
        let handle = self.get_public_key_handle(identifier).await?;
        Pkcs11Client::get_verifying_key(self, handle).await
    }

    async fn sign_ecdsa(&self, identifier: &str, data: &[u8]) -> std::result::Result<Signature, Self::Error> {
        let handle = self.get_private_key_handle(identifier).await?;
        let signature = Pkcs11Client::sign(self, &handle, data).await?;
        Ok(Signature::from_slice(&signature)?)
    }

    async fn sign_hmac(&self, identifier: &str, data: &[u8]) -> std::result::Result<Vec<u8>, Self::Error> {
        let handle = self.get_secret_key_handle(identifier).await?;
        Pkcs11Client::sign(self, &handle, data).await
    }

    async fn verify_hmac(
        &self,
        identifier: &str,
        data: &[u8],
        signature: Vec<u8>,
    ) -> std::result::Result<(), Self::Error> {
        let handle = self.get_secret_key_handle(identifier).await?;
        Pkcs11Client::verify(self, &handle, data, signature).await
    }

    async fn encrypt_gcm<T>(&self, identifier: &str, data: Vec<u8>) -> Result<Encrypted<T>> {
        let handle = self.get_secret_key_handle(identifier).await?;
        let (encrypted_data, initialization_vector) = Pkcs11Client::encrypt_gcm(self, &handle, data).await?;
        Ok(Encrypted::new(encrypted_data, initialization_vector))
    }

    async fn decrypt_gcm<T>(&self, identifier: &str, encrypted: Encrypted<T>) -> Result<Vec<u8>> {
        let handle = self.get_secret_key_handle(identifier).await?;
        Pkcs11Client::decrypt_gcm(self, &handle, encrypted.iv, encrypted.data).await
    }

    #[measure(name = "nlwallet_pkcs11_operations", "service" => "pkcs11")]
    async fn encrypt_siv<T>(&self, key: &AesSivKeyIdentifiers, plaintext: Vec<u8>) -> Result<SivEncrypted<T>> {
        let key = key.clone();

        let ciphertext = self
            .with_session(move |session| {
                let key = session.find_aes_siv_key(key)?;
                aes_siv_encrypt(&session, &key, plaintext).map_err(HsmError::AesSiv)
            })
            .await?;

        Ok(SivEncrypted::new(ciphertext))
    }

    #[measure(name = "nlwallet_pkcs11_operations", "service" => "pkcs11")]
    async fn decrypt_siv<T>(
        &self,
        key: &AesSivKeyIdentifiers,
        ciphertext: SivEncrypted<T>,
    ) -> Result<Zeroizing<Vec<u8>>> {
        let key = key.clone();
        let ciphertext = ciphertext.into();

        self.with_session(move |session| {
            let key = session.find_aes_siv_key(key)?;
            aes_siv_decrypt(&session, &key, ciphertext).map_err(HsmError::AesSiv)
        })
        .await
    }
}

impl Pkcs11Client for Pkcs11Hsm {
    #[measure(name = "nlwallet_pkcs11_operations", "service" => "pkcs11")]
    async fn get_secret_key_handle(&self, identifier: &str) -> Result<SecretKeyHandle> {
        self.get_key_handle(identifier, HandleType::Secret)
            .await
            .map(SecretKeyHandle)
    }

    #[measure(name = "nlwallet_pkcs11_operations", "service" => "pkcs11")]
    async fn get_private_key_handle(&self, identifier: &str) -> Result<PrivateKeyHandle> {
        self.get_key_handle(identifier, HandleType::Private)
            .await
            .map(PrivateKeyHandle)
    }

    #[measure(name = "nlwallet_pkcs11_operations", "service" => "pkcs11")]
    async fn get_public_key_handle(&self, identifier: &str) -> Result<PublicKeyHandle> {
        self.get_key_handle(identifier, HandleType::Public)
            .await
            .map(PublicKeyHandle)
    }

    #[measure(name = "nlwallet_pkcs11_operations", "service" => "pkcs11")]
    async fn get_verifying_key(&self, public_key_handle: PublicKeyHandle) -> Result<VerifyingKey> {
        self.with_session(move |session| session.read_verifying_key(public_key_handle))
            .await
    }

    #[measure(name = "nlwallet_pkcs11_operations", "service" => "pkcs11")]
    async fn sign<KH: SignVerifyKeyHandle>(&self, key_handle: &KH, data: &[u8]) -> Result<Vec<u8>> {
        let pool = self.pool.clone();
        let data_hash = sha256(data);
        let object_handle = key_handle.to_object_handle();

        spawn::blocking(move || {
            let mechanism = KH::mechanism();
            let session = pool.get()?;
            let signature = session.sign(&mechanism, object_handle, &data_hash)?;
            Ok(signature)
        })
        .await
    }

    #[measure(name = "nlwallet_pkcs11_operations", "service" => "pkcs11")]
    async fn verify<KH: SignVerifyKeyHandle>(&self, key_handle: &KH, data: &[u8], signature: Vec<u8>) -> Result<()> {
        let pool = self.pool.clone();
        let data_hash = sha256(data);
        let object_handle = key_handle.to_object_handle();

        spawn::blocking(move || {
            let mechanism = KH::mechanism();
            let session = pool.get()?;
            session.verify(&mechanism, object_handle, &data_hash, &signature)?;

            Ok(())
        })
        .await
    }

    #[measure(name = "nlwallet_pkcs11_operations", "service" => "pkcs11")]
    async fn encrypt_gcm(
        &self,
        key_handle: &SecretKeyHandle,
        data: Vec<u8>,
    ) -> Result<(Vec<u8>, InitializationVector)> {
        let pool = self.pool.clone();
        let object_handle = key_handle.to_object_handle();

        spawn::blocking(move || {
            let mut iv = InitializationVector(random_bytes(AES_GCM_IV_BYTES_SIZE));
            let session = pool.get()?;
            let gcm_params = GcmParams::new(iv.0.as_mut_slice(), &[], AES_AUTHENTICATION_TAG_BITS.into())?;
            let encrypted_data = session.encrypt(&Mechanism::AesGcm(gcm_params), object_handle, &data)?;
            Ok((encrypted_data, iv))
        })
        .await
    }

    #[measure(name = "nlwallet_pkcs11_operations", "service" => "pkcs11")]
    async fn decrypt_gcm(
        &self,
        key_handle: &SecretKeyHandle,
        mut iv: InitializationVector,
        encrypted_data: Vec<u8>,
    ) -> Result<Vec<u8>> {
        let pool = self.pool.clone();
        let object_handle = key_handle.to_object_handle();

        spawn::blocking(move || {
            let session = pool.get()?;
            let gcm_params = GcmParams::new(iv.0.as_mut_slice(), &[], AES_AUTHENTICATION_TAG_BITS.into())?;
            let data = session.decrypt(&Mechanism::AesGcm(gcm_params), object_handle, &encrypted_data)?;
            Ok(data)
        })
        .await
    }
}

#[cfg(feature = "test")]
impl Pkcs11Hsm {
    /// Imports an AES-256 key with a caller-chosen value, so that known-answer tests have a key
    /// whose value is known on both sides. There is no production use for this: every other key in
    /// this module is generated by the token and never leaves it.
    ///
    /// Not all tokens allow this, and those that refuse do so by policy rather than because the
    /// call was wrong; see [`HsmError::is_key_import_unsupported()`].
    pub async fn import_aes_key(
        &self,
        identifier: &str,
        usage: crate::service::test::AesKeyUsage,
        key: [u8; 32],
    ) -> Result<SecretKeyHandle> {
        let identifier = String::from(identifier);

        self.with_session(move |session| session.import_aes_key(&identifier, usage, key))
            .await
    }
}

#[cfg(feature = "test")]
impl Pkcs11Session {
    /// See [`Pkcs11Hsm::import_aes_key()`]. The key is a session object, so it is gone once this session is closed.
    pub(crate) fn import_aes_key(
        &self,
        identifier: &str,
        usage: crate::service::test::AesKeyUsage,
        key: [u8; 32],
    ) -> Result<SecretKeyHandle> {
        // The same template as `generate_aes_key()`, except that the key's value is supplied
        // rather than only its length.
        let template = &[
            usage.attribute(),
            Attribute::Token(false),
            Attribute::Private(true),
            Attribute::Sensitive(true),
            Attribute::Extractable(false),
            Attribute::Class(ObjectClass::SECRET_KEY),
            Attribute::KeyType(KeyType::AES),
            Attribute::Value(key.to_vec()),
            Attribute::Label(identifier.into()),
        ];

        let handle = self.0.create_object(template)?;

        Ok(SecretKeyHandle(handle))
    }
}
