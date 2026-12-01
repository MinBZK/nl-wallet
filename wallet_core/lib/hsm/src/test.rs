use std::collections::VecDeque;
use std::io::Read;
use std::io::Write;
use std::num::NonZeroUsize;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use config::Config;
use config::ConfigError;
use crypto::aes_siv::AesSivKey;
use crypto::aes_siv::aes_siv_decrypt;
use crypto::aes_siv::aes_siv_encrypt;
use crypto::aes_siv::test::AES_SIV_TEST_CASES;
use crypto::aes_siv::test::test_aes_cmac;
use crypto::aes_siv::test::test_aes_ctr;
use crypto::aes_siv::test::test_aes_siv_decrypt;
use crypto::aes_siv::test::test_aes_siv_encrypt;
use crypto::utils::random_bytes;
use crypto::utils::sha256;
use p256::ecdsa::SigningKey;
use p256::ecdsa::VerifyingKey;
use p256::ecdsa::signature::Verifier;
use p256::elliptic_curve::Generate;
use regex::regex;
use serde::Deserialize;
use serde_with::serde_as;
use tempfile::TempDir;
use utils::path::prefix_local_path;

use crate::model::AesSivKeyIdentifiers;
use crate::model::Hsm;
use crate::model::TestHsm;
use crate::model::encrypted::Encrypted;
use crate::model::encrypted::SivEncrypted;
use crate::model::encrypter::Decrypter;
use crate::model::encrypter::Encrypter;
use crate::model::mock::MockHsm;
use crate::service::AES_BLOCK_SIZE;
use crate::service::AesKeyUsage;
use crate::service::HsmError;
use crate::service::Pkcs11Hsm;
use crate::service::Pkcs11Session;
use crate::service::SecretKeyHandle;
use crate::service::TestPkcs11Client;
use crate::settings;

pub async fn execute_hsm_test<F>(description: String, test: F)
where
    F: AsyncFnOnce(TestCase<Pkcs11Hsm>),
{
    let hsm_setup = HsmSetup::new();
    let test_case = TestCase::new(&hsm_setup, "hsm.toml", description);
    test(test_case).await;
}

static HSM_SETUP: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
pub struct HsmSetup {
    _temp_dir: Option<TempDir>,
}

impl HsmSetup {
    pub fn new() -> HsmSetup {
        // Check for nextest, as this setup does not work with normal cargo test. The reason is that
        // nextest has a process per test setup instead of single process for each test binary used
        // by cargo test. Tests using the HSM should have a `#[serial(hsm)]` macro to ensure serial
        // execution when running via cargo test.
        match std::env::var("NEXTEST") {
            Ok(val) if &val == "1" => {}
            _ => return HsmSetup { _temp_dir: None },
        }

        // Should only run once
        if HSM_SETUP.swap(true, std::sync::atomic::Ordering::SeqCst) {
            panic!("HSM setup should only be ran once")
        }

        // Read config
        let home_dir = std::env::home_dir().expect("no home directory");
        let mut config = String::with_capacity(1024);
        std::fs::File::open(home_dir.join(".config/softhsm2/softhsm2.conf"))
            .expect("could not open softhsm2 config file")
            .read_to_string(&mut config)
            .expect("could not read softhsm2 config file");

        // Create config dir and token dir
        let temp_dir = TempDir::new().expect("failed to create temporary directory");
        let token_dir = temp_dir.path().join("tokens");

        // Get current token dir
        let caps = regex!(r#"(?m)^(directories\.tokendir) *= *(.+)$"#)
            .captures(config.as_str())
            .expect("could not find token dir pattern");

        // Replace token dir in our own config
        let mut temp_config = String::with_capacity(config.len());
        temp_config.push_str(&config[..caps.get_match().start()]);
        temp_config.push_str(&caps[1]);
        temp_config.push_str(" = ");
        temp_config.push_str(token_dir.to_str().expect("unicode path error"));
        temp_config.push_str(&config[caps.get_match().end()..]);

        // Copy source token dir to destination
        let source_dir = caps[2].parse().expect("unicode path error");
        copy_dir(source_dir, token_dir).expect("failed to copy tokens directory");

        // Create config file
        let config_file = temp_dir.path().join("softhsm2.conf");
        std::fs::File::create(&config_file)
            .expect("could not create config file")
            .write_all(temp_config.as_bytes())
            .expect("could not write config file");

        // Set env var
        let env_value = config_file.to_str().expect("unicode path error");
        unsafe { std::env::set_var("SOFTHSM2_CONF", env_value) };

        HsmSetup {
            _temp_dir: Some(temp_dir),
        }
    }

    pub fn pkcs11_hsm(&self, settings: settings::Hsm) -> Result<Pkcs11Hsm, HsmError> {
        Pkcs11Hsm::from_settings(settings)
    }
}

fn copy_dir(src: PathBuf, dst: PathBuf) -> std::io::Result<()> {
    let mut queue = VecDeque::from([(src, dst)]);
    while let Some((src, dst)) = queue.pop_front() {
        std::fs::create_dir(dst.as_path())?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            let src_path = entry.path();
            let dst_path = dst.join(entry.file_name());

            if entry.file_type()?.is_dir() {
                queue.push_back((src_path, dst_path));
            } else {
                std::fs::copy(src_path, dst_path)?;
            }
        }
    }
    Ok(())
}

#[serde_as]
#[derive(Clone, Deserialize)]
struct TestSettings {
    pub(crate) hsm: settings::Hsm,
}

impl TestSettings {
    fn new(config_file: &Path) -> Result<Self, ConfigError> {
        Config::builder()
            .add_source(config::File::from(prefix_local_path(config_file).as_ref()).required(true))
            .build()?
            .try_deserialize()
    }
}

pub struct TestCase<H> {
    identifier_prefix: String,
    hsm: H,
}

impl<H> TestCase<H> {
    /// Convenience function for test functions, returning the HSM as well as one key identifier for use in the test.
    pub fn test_params(&self) -> (&H, String) {
        let id = self.new_identifier();
        (&self.hsm, id)
    }

    pub fn new_identifier(&self) -> String {
        new_identifier(&self.identifier_prefix)
    }
}

fn new_identifier(identifier_prefix: &str) -> String {
    format!("{}-{}", identifier_prefix, crypto::utils::random_string(8))
}

impl TestCase<MockHsm<HsmError>> {
    pub fn mock(identifier_prefix: String) -> Self {
        Self {
            identifier_prefix,
            hsm: MockHsm::default(),
        }
    }
}

impl TestCase<Pkcs11Hsm> {
    pub fn new(hsm_setup: &HsmSetup, config_file: &str, identifier_prefix: String) -> Self {
        let settings = TestSettings::new(config_file.as_ref()).unwrap();
        let hsm = hsm_setup.pkcs11_hsm(settings.hsm.clone()).unwrap();
        Self { identifier_prefix, hsm }
    }
}

// These methods are to be called by integration tests.
impl<H> TestCase<H> {
    pub async fn sign_sha256_hmac(self: TestCase<H>)
    where
        H: TestHsm,
    {
        let (hsm, identifier) = self.test_params();
        let data = random_bytes(32);

        TestHsm::generate_generic_secret_key(hsm, &identifier).await.unwrap();
        let signature = hsm.sign_hmac(&identifier, &data).await.unwrap();
        hsm.verify_hmac(&identifier, &data, signature).await.unwrap();
    }

    pub async fn sign_ecdsa(self: TestCase<H>)
    where
        H: TestHsm,
    {
        let (hsm, identifier) = self.test_params();
        let data = Arc::new(random_bytes(32));

        TestHsm::generate_signing_key_pair(hsm, &identifier).await.unwrap();

        let signature = hsm.sign_ecdsa(&identifier, &data).await.unwrap();
        let verifying_key = Hsm::get_verifying_key(hsm, &identifier).await.unwrap();
        verifying_key.verify(&data, &signature).unwrap();
    }

    pub async fn encrypt_decrypt(self: TestCase<H>)
    where
        H: TestHsm,
    {
        let (hsm, identifier) = self.test_params();
        let data = random_bytes(32);

        TestHsm::generate_aes_key(hsm, &identifier, AesKeyUsage::Encrypt)
            .await
            .unwrap();

        let encrypted: Encrypted<Vec<u8>> = Hsm::encrypt_gcm(hsm, &identifier, data.clone()).await.unwrap();
        assert_ne!(data.clone(), encrypted.data.clone());

        let decrypted = Hsm::decrypt_gcm(hsm, &identifier, encrypted).await.unwrap();
        assert_eq!(data, decrypted);
    }

    pub async fn encrypt_decrypt_verifying_key(self: TestCase<H>)
    where
        H: TestHsm + Encrypter<VerifyingKey> + Decrypter<VerifyingKey>,
    {
        let (hsm, identifier) = self.test_params();

        TestHsm::generate_aes_key(hsm, &identifier, AesKeyUsage::Encrypt)
            .await
            .unwrap();

        let verifying_key = *SigningKey::generate().verifying_key();
        let encrypted = Encrypter::encrypt(hsm, &identifier, verifying_key).await.unwrap();

        let decrypted = Decrypter::decrypt(hsm, &identifier, encrypted).await.unwrap();

        assert_eq!(verifying_key, decrypted);
    }

    pub async fn wrap_key_and_sign(self: TestCase<H>)
    where
        H: TestHsm,
    {
        let (hsm, identifier) = self.test_params();

        TestHsm::generate_aes_key(hsm, &identifier, AesKeyUsage::Encrypt)
            .await
            .unwrap();

        let (_, wrapped) = hsm
            .generate_wrapped_keys(&identifier, NonZeroUsize::MIN)
            .await
            .unwrap()
            .into_first();
        let public_key = *wrapped.public_key();

        // Sign the SHA-256 digest of a message, so that the signature verifies as a normal ECDSA signature
        // over the message itself.
        let message = random_bytes(32);
        let signature = hsm.sign_wrapped(&identifier, wrapped, sha256(&message)).await.unwrap();

        public_key.verify(&message, &signature).unwrap();
    }
}

// These tests are not generic over `H`, unlike those above, because they use the crate-private
// `Pkcs11Client` API directly, or need to import keys with known values. Only `Pkcs11Hsm` can do either.
impl TestCase<Pkcs11Hsm> {
    pub async fn encrypt_ctr(self: TestCase<Pkcs11Hsm>) {
        let (hsm, identifier) = self.test_params();

        let key_handle = TestPkcs11Client::generate_aes_key(hsm, &identifier, AesKeyUsage::Encrypt)
            .await
            .unwrap();

        hsm.with_session(move |session| {
            let data = random_bytes(32);
            let counter_block: [u8; AES_BLOCK_SIZE] = random_bytes(AES_BLOCK_SIZE).try_into().unwrap();
            let encrypted = session.encrypt_ctr(key_handle, counter_block, &data).unwrap();
            assert_ne!(data, encrypted);

            // When encrypting something with the same key and same counter block, CTR encryption should be
            // deterministic.
            let encrypted_again = session.encrypt_ctr(key_handle, counter_block, &data).unwrap();
            assert_eq!(encrypted_again, encrypted);

            // CTR turns the block cipher into a stream cipher, so there is no padding and the
            // ciphertext is exactly as long as the plaintext.
            assert_eq!(data.len(), encrypted.len());

            // AES-CTR is symmetric, so encrypting the ciphertext under the same counter block returns
            // the plaintext.
            let decrypted = session.encrypt_ctr(key_handle, counter_block, &encrypted).unwrap();
            assert_eq!(data, decrypted);

            Ok(())
        })
        .await
        .unwrap();
    }

    pub async fn cmac(self: TestCase<Pkcs11Hsm>) {
        let (hsm, identifier) = self.test_params();

        // Note that a CMAC key is generated here, not an encryption key: the two usages are
        // mutually exclusive. SoftHSM does not enforce CKA_SIGN, so it would accept an encryption
        // key here, but a stricter HSM will not.
        let key_handle = TestPkcs11Client::generate_aes_key(hsm, &identifier, AesKeyUsage::Cmac)
            .await
            .unwrap();

        hsm.with_session(move |session| {
            let data = random_bytes(32);

            // The length is checked by the return type: a CMAC is exactly one block.
            let cmac: [u8; 16] = session.cmac(key_handle, &data).unwrap();

            // The same message under the same key gives the same tag, ...
            let cmac_again = session.cmac(key_handle, &data).unwrap();
            assert_eq!(cmac, cmac_again);

            // ... and a different message a different one.
            let other_cmac = session.cmac(key_handle, &random_bytes(32)).unwrap();
            assert_ne!(cmac, other_cmac);

            Ok(())
        })
        .await
        .unwrap();
    }

    pub async fn aes_siv(self: TestCase<Pkcs11Hsm>) {
        let mac_key_id = self.new_identifier();
        let enc_key_id = self.new_identifier();

        let hsm = &self.hsm;

        // Note the usages: CMAC needs CKA_SIGN, CTR needs CKA_ENCRYPT, and the two halves of K
        // must be distinct keys.
        let mac_key = TestPkcs11Client::generate_aes_key(hsm, &mac_key_id, AesKeyUsage::Cmac)
            .await
            .unwrap();
        let encryption_key = TestPkcs11Client::generate_aes_key(hsm, &enc_key_id, AesKeyUsage::Encrypt)
            .await
            .unwrap();

        let key = AesSivKey::try_new(mac_key, encryption_key).unwrap();

        hsm.with_session(move |session| {
            // Test for some sizes. 16 bytes is the minimum supported plaintext size.
            for len in [16, 32, 255] {
                let plaintext: Vec<u8> = (0..len).map(|i| i as u8).collect();

                let ciphertext = aes_siv_encrypt(&session, &key, plaintext.clone()).unwrap();
                assert_eq!(ciphertext.len(), 16 + plaintext.len());

                // AES-SIV is deterministic: encrypting the plaintext two times results in equal ciphertexts.
                let ciphertext_again = aes_siv_encrypt(&session, &key, plaintext.clone()).unwrap();
                assert_eq!(ciphertext, ciphertext_again);

                assert_eq!(
                    aes_siv_decrypt(&session, &key, ciphertext).unwrap().as_slice(),
                    plaintext.as_slice()
                );
            }

            Ok(())
        })
        .await
        .unwrap();
    }

    // The properties of AES-SIV itself are covered by the `aes_siv` tests and the test vectors. The three tests
    // below cover what the identifier-based methods add: resolving keys by identifier.
    pub async fn encrypt_decrypt_siv(self: TestCase<Pkcs11Hsm>) {
        let key = self.generate_siv_key().await;
        let plaintext = random_bytes(32);

        let ciphertext: SivEncrypted<Vec<u8>> = self.hsm.encrypt_siv(&key, plaintext.clone()).await.unwrap();
        let decrypted = self.hsm.decrypt_siv(&key, ciphertext).await.unwrap();

        assert_eq!(decrypted.as_slice(), plaintext.as_slice());
    }

    pub async fn encrypt_siv_different_keys(self: TestCase<Pkcs11Hsm>) {
        let key = self.generate_siv_key().await;
        let other_key = self.generate_siv_key().await;
        let plaintext = random_bytes(32);

        let ciphertext: SivEncrypted<Vec<u8>> = self.hsm.encrypt_siv(&key, plaintext.clone()).await.unwrap();
        let other_ciphertext = self.hsm.encrypt_siv(&other_key, plaintext).await.unwrap();

        assert_ne!(ciphertext, other_ciphertext);
    }

    pub async fn encrypt_siv_missing_key(self: TestCase<Pkcs11Hsm>) {
        let missing_key = AesSivKeyIdentifiers {
            mac_key: self.new_identifier(),
            encryption_key: self.new_identifier(),
        };

        let error = self
            .hsm
            .encrypt_siv::<Vec<u8>>(&missing_key, random_bytes(32))
            .await
            .unwrap_err();

        assert!(matches!(error, HsmError::KeyNotFound(_)));
    }

    /// Generates the two halves of an AES-SIV key, with the key usage each of them needs.
    async fn generate_siv_key(&self) -> AesSivKeyIdentifiers {
        let mac_key_identifier = self.new_identifier();
        let encryption_key_identifier = self.new_identifier();

        TestHsm::generate_aes_key(&self.hsm, &mac_key_identifier, AesKeyUsage::Cmac)
            .await
            .unwrap();
        TestHsm::generate_aes_key(&self.hsm, &encryption_key_identifier, AesKeyUsage::Encrypt)
            .await
            .unwrap();

        AesSivKeyIdentifiers {
            mac_key: mac_key_identifier,
            encryption_key: encryption_key_identifier,
        }
    }

    /// Runs the pinned AES-SIV vectors from the `crypto` crate through the HSM, checking that the
    /// PKCS#11 primitives produce RFC 5297 output rather than merely output they agree with
    /// themselves on.
    ///
    /// This also tests the `CK_AES_CTR_PARAMS` marshalling in `Pkcs11Session::encrypt_ctr()`, and
    /// with it the `cryptoki-sys` patch in the workspace manifest that keeps that struct's layout
    /// in step with the one `cryptoki` itself uses. Neither has anything else watching it.
    ///
    /// Known answers need keys with known values, so this imports its keys instead of generating
    /// them. SoftHSM supports this, but a production HSM will not. If these tests would be run
    /// against an actual HSM, these tests will fail and will have to be disabled.
    pub async fn aes_siv_encrypt_test_vectors(self: TestCase<Pkcs11Hsm>) {
        self.ensure_keys_can_be_imported(&self.hsm).await;

        let identifier_prefix = self.identifier_prefix.clone();
        self.hsm
            .with_session(move |session| {
                test_aes_siv_encrypt(&session, siv_key_importer(&session, &identifier_prefix));
                Ok(())
            })
            .await
            .unwrap();
    }

    pub async fn aes_siv_decrypt_test_vectors(self: TestCase<Pkcs11Hsm>) {
        self.ensure_keys_can_be_imported(&self.hsm).await;

        let identifier_prefix = self.identifier_prefix.clone();
        self.hsm
            .with_session(move |session| {
                test_aes_siv_decrypt(&session, siv_key_importer(&session, &identifier_prefix));
                Ok(())
            })
            .await
            .unwrap();
    }

    /// Runs the pinned AES-SIV vectors through [`Hsm::encrypt_siv()`] and [`Hsm::decrypt_siv()`]. Next
    /// to the vectors above, this checks that the two halves of the key end up at the right primitive:
    /// with K1 and K2 swapped, a round trip would still succeed, but the output would not match.
    pub async fn encrypt_decrypt_siv_test_vectors(self: TestCase<Pkcs11Hsm>) {
        self.ensure_keys_can_be_imported(&self.hsm).await;

        for (index, case) in AES_SIV_TEST_CASES.iter().enumerate() {
            let (mac_key, encryption_key) = case.keys();
            let mac_key_identifier = self.new_identifier();
            let encryption_key_identifier = self.new_identifier();

            self.hsm
                .import_aes_key(&mac_key_identifier, AesKeyUsage::Cmac, mac_key)
                .await
                .unwrap();
            self.hsm
                .import_aes_key(&encryption_key_identifier, AesKeyUsage::Encrypt, encryption_key)
                .await
                .unwrap();

            let key = AesSivKeyIdentifiers {
                mac_key: mac_key_identifier,
                encryption_key: encryption_key_identifier,
            };

            let ciphertext: SivEncrypted<Vec<u8>> = self.hsm.encrypt_siv(&key, case.plaintext.to_vec()).await.unwrap();
            assert_eq!(ciphertext.as_ref(), case.expected, "case {index}");

            let plaintext = self
                .hsm
                .decrypt_siv(&key, SivEncrypted::<Vec<u8>>::new(case.expected.to_vec()))
                .await
                .unwrap();
            assert_eq!(plaintext.as_slice(), case.plaintext, "case {index}");
        }
    }

    pub async fn aes_cmac_test_vectors(self: TestCase<Pkcs11Hsm>) {
        self.ensure_keys_can_be_imported(&self.hsm).await;

        let identifier_prefix = self.identifier_prefix.clone();
        self.hsm
            .with_session(move |session| {
                test_aes_cmac(&session, key_importer(&session, &identifier_prefix, AesKeyUsage::Cmac));
                Ok(())
            })
            .await
            .unwrap();
    }

    pub async fn aes_ctr_test_vectors(self: TestCase<Pkcs11Hsm>) {
        self.ensure_keys_can_be_imported(&self.hsm).await;

        let identifier_prefix = self.identifier_prefix.clone();
        self.hsm
            .with_session(move |session| {
                test_aes_ctr(
                    &session,
                    key_importer(&session, &identifier_prefix, AesKeyUsage::Encrypt),
                );
                Ok(())
            })
            .await
            .unwrap();
    }

    /// Ensure that we can import keys into the HSM. If not, this function will panic.
    async fn ensure_keys_can_be_imported(&self, hsm: &Pkcs11Hsm) {
        match hsm
            .import_aes_key(&self.new_identifier(), AesKeyUsage::Cmac, [0; 32])
            .await
        {
            Ok(_) => {}
            Err(error) if error.is_key_import_unsupported() => {
                // These tests are currently only run against SoftHSM, which can import keys.
                panic!(
                    "Cannot import keys. This HSM (simulator) does not accept imported key material ({error}). \
                     Disable this test."
                );
            }
            Err(error) => panic!("failed to import AES key: {error}"),
        }
    }
}

/// Imports a key for the CMAC and CTR vectors, in the session that goes on to use it.
fn key_importer(
    session: &Pkcs11Session,
    identifier_prefix: &str,
    usage: AesKeyUsage,
) -> impl Fn([u8; 32]) -> SecretKeyHandle {
    move |key| {
        session
            .import_aes_key(&new_identifier(identifier_prefix), usage, key)
            .expect("failed to import AES key")
    }
}

/// The two-key counterpart of [`key_importer()`], for the AES-SIV vectors, which need a CMAC and a CTR key per
/// case.
fn siv_key_importer(
    session: &Pkcs11Session,
    identifier_prefix: &str,
) -> impl Fn(([u8; 32], [u8; 32])) -> (SecretKeyHandle, SecretKeyHandle) {
    let cmac_key_importer = key_importer(session, identifier_prefix, AesKeyUsage::Cmac);
    let ctr_key_importer = key_importer(session, identifier_prefix, AesKeyUsage::Encrypt);

    move |(mac_key, encryption_key)| (cmac_key_importer(mac_key), ctr_key_importer(encryption_key))
}
