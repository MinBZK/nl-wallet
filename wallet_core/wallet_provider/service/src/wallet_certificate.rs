use std::time::Duration;

use chrono::DateTime;
use chrono::Utc;
use crypto::keys::SecureEcdsaKey;
use crypto::kid::Kid;
use hsm::model::Hsm;
use hsm::model::encrypted::Encrypted;
use hsm::model::encrypter::Decrypter;
use hsm::service::HsmError;
use jwt::PublicKeyByKid;
use jwt::SignedJwt;
use p256::ecdsa::VerifyingKey;
use p256::pkcs8::EncodePublicKey;
use tracing::debug;
use utils::generator::Generator;
use wallet_account::messages::registration::WalletCertificate;
use wallet_account::messages::registration::WalletCertificateClaims;
use wallet_provider_domain::keys::KidPair;
use wallet_provider_domain::model::QueryResult;
use wallet_provider_domain::model::wallet_user::WalletId;
use wallet_provider_domain::model::wallet_user::WalletUser;
use wallet_provider_domain::model::wallet_user::WalletUserState;
use wallet_provider_domain::model::wallet_user::WithKid;
use wallet_provider_domain::repository::Committable;
use wallet_provider_domain::repository::TransactionStarter;
use wallet_provider_domain::repository::WalletUserRepository;

use crate::account_server::UserState;
use crate::account_server::WalletCertificateError;
use crate::instructions::PinCheckOptions;
use crate::keys::WalletCertificateSigningKey;
use crate::keys::pin_hmac_key_identifier;
use crate::keys::pin_pubkey_encryption_key_identifier;

const WALLET_CERTIFICATE_VERSION: u32 = 0;

#[expect(clippy::too_many_arguments, reason = "Constructor of WalletCertificate")]
pub async fn new_wallet_certificate<H>(
    issuer: String,
    certificate_signing_kid: &Kid,
    wallet_certificate_signing_key: &impl WalletCertificateSigningKey,
    wallet_id: WalletId,
    wallet_hw_pubkey: VerifyingKey,
    wallet_pin_pubkey: &VerifyingKey,
    validity: Duration,
    hsm: &H,
    time: &impl Generator<DateTime<Utc>>,
) -> Result<WalletCertificate, WalletCertificateError>
where
    H: Hsm<Error = HsmError>,
{
    let pin_pubkey_hash = sign_pin_pubkey(
        wallet_pin_pubkey,
        &pin_hmac_key_identifier(certificate_signing_kid),
        hsm,
    )
    .await?;

    let iat = time.generate();
    let cert = WalletCertificateClaims {
        wallet_id: wallet_id.into(),
        hw_pubkey: wallet_hw_pubkey.into(),
        pin_pubkey_hash,
        version: WALLET_CERTIFICATE_VERSION,

        iss: issuer,
        iat,
        exp: iat + validity,
    };

    SignedJwt::sign_with_sub_and_kid(cert, wallet_certificate_signing_key)
        .await
        .map(Into::into)
        .map_err(WalletCertificateError::JwtSigning)
}

async fn parse_claims_and_retrieve_wallet_user<'a, T, R>(
    certificate: &WalletCertificate,
    certificate_signing_pubkeys: &'a impl PublicKeyByKid<'a>,
    wallet_user_repository: &R,
    include_blocked: bool,
) -> Result<(WalletUser, WalletCertificateClaims, Kid), WalletCertificateError>
where
    T: Committable,
    R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
{
    debug!("Parsing and verifying the provided certificate");

    let (header, claims) = certificate
        .parse_and_verify_with_sub_by_kid(certificate_signing_pubkeys)
        .map_err(WalletCertificateError::Validation)?;

    // this should never fail, as the `kid` is also used to verify the Wallet Certificate
    let kid = Kid::try_from(header.kid).map_err(WalletCertificateError::InvalidKid)?;

    debug!("Starting database transaction");

    let tx = wallet_user_repository.begin_transaction().await?;

    debug!("Fetching the user associated to the provided certificate");

    let user_result = wallet_user_repository
        .find_wallet_user_by_wallet_id(&tx, &claims.wallet_id.clone().into())
        .await?;
    tx.commit().await?;

    match user_result {
        QueryResult::NotFound => {
            debug!("No user found for the provided certificate: {}", &claims.wallet_id);
            Err(WalletCertificateError::UserNotRegistered)
        }
        QueryResult::Found(user_boxed) if !include_blocked && matches!(user_boxed.state, WalletUserState::Blocked) => {
            debug!("User found for the provided certificate is blocked");
            Err(WalletCertificateError::UserBlocked)
        }
        QueryResult::Found(user_boxed) => {
            let user = *user_boxed;
            Ok((user, claims, kid))
        }
    }
}

/// Specifies which validations to do with with a PIN public key.
#[derive(Clone)]
pub enum PinKeyChecks {
    /// Verify the ECDSA signature over the instruction set with the PIN public key,
    /// and check that the HMAC of the PIN public key is present in the certificate.
    /// Normally instructions should use this variant.
    AllChecks,

    /// Verify only the ECDSA signature over the instruction set with the PIN public key,
    /// and not that the HMAC of the PIN public key is present in the certificate.
    /// Only appropriate when the instruction is verified with some other PIN public key
    /// than the user's stored PIN public key.
    SkipCertificateMatching,
}

pub async fn verify_wallet_certificate_pin_public_key<H>(
    claims: WalletCertificateClaims,
    certificate_kid: &Kid,
    pin_pubkey_encryption_kids: &KidPair,
    pin_checks: PinKeyChecks,
    encrypted_pin_pubkey: WithKid<Encrypted<VerifyingKey>>,
    hsm: &H,
) -> Result<(), WalletCertificateError>
where
    H: Decrypter<VerifyingKey, Error = HsmError> + Hsm<Error = HsmError>,
{
    debug!("Decrypt the encrypted pin public key");

    if !matches!(pin_checks, PinKeyChecks::AllChecks) {
        return Ok(());
    }

    pin_pubkey_encryption_kids.validate(&encrypted_pin_pubkey.kid)?;

    let pin_pubkey = Decrypter::decrypt(
        hsm,
        &pin_pubkey_encryption_key_identifier(&encrypted_pin_pubkey.kid),
        encrypted_pin_pubkey.value,
    )
    .await?;

    // Use the HMAC key belonging to the same `kid` as the one that signed the wallet certificate
    let pin_hash_verification = verify_pin_pubkey(
        &pin_pubkey,
        claims.pin_pubkey_hash,
        &pin_hmac_key_identifier(certificate_kid),
        hsm,
    )
    .await;

    debug!("Verifying the pin and hardware public keys matches those in the provided certificate");

    if pin_hash_verification.is_err() {
        return Err(WalletCertificateError::PinPubKeyMismatch);
    }

    Ok(())
}

/// - Verify the provided [`WalletCertificate`]
/// - Retrieve the [`WalletUser`] from the DB using the `wallet_id` from the verified [`WalletCertificate`]
/// - Check that the provided PIN key and the HW key in the [`WalletUser`] are present in the (verified) wallet
///   certificate
/// - Return the [`WalletUser`].
pub async fn verify_wallet_certificate<'a, T, R, F, H, P, S>(
    certificate: &WalletCertificate,
    certificate_signing_pubkeys: &'a impl PublicKeyByKid<'a>,
    pin_pubkey_encryption_kids: &KidPair,
    pin_checks: PinCheckOptions,
    pin_pubkey: P,
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, S>,
) -> Result<(WalletUser, WithKid<Encrypted<VerifyingKey>>), WalletCertificateError>
where
    T: Committable,
    R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
    H: Decrypter<VerifyingKey, Error = HsmError> + Hsm<Error = HsmError>,
    P: Fn(&WalletUser) -> WithKid<Encrypted<VerifyingKey>>,
{
    debug!("Parsing and verifying the provided certificate");

    let (user, claims, kid) = parse_and_verify_wallet_cert_using_hw_pubkey(
        certificate,
        certificate_signing_pubkeys,
        pin_checks.allow_for_blocked_users,
        &user_state.repositories,
    )
    .await?;

    let pin_pubkey = pin_pubkey(&user);

    verify_wallet_certificate_pin_public_key(
        claims,
        &kid,
        pin_pubkey_encryption_kids,
        pin_checks.key_checks,
        pin_pubkey.clone(),
        &user_state.wallet_user_hsm,
    )
    .await?;

    Ok((user, pin_pubkey))
}

/// - Verify the provided [`WalletCertificate`]
/// - Retrieve the [`WalletUser`] from the DB using the `wallet_id` from the verified [`WalletCertificate`]
/// - Check that the HW key in the [`WalletUser`] are present in the (verified) wallet certificate
/// - Returns a tuple of the [`WalletUser`], [`WalletCertificateClaims`] and the [`Kid`] of the key that signed the
///   wallet certificate.
pub async fn parse_and_verify_wallet_cert_using_hw_pubkey<'a, T, R>(
    certificate: &WalletCertificate,
    certificate_signing_pubkeys: &'a impl PublicKeyByKid<'a>,
    allow_for_blocked_users: bool,
    repositories: &R,
) -> Result<(WalletUser, WalletCertificateClaims, Kid), WalletCertificateError>
where
    T: Committable,
    R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
{
    debug!("Parsing and verifying the provided certificate");

    let (user, claims, kid) = parse_claims_and_retrieve_wallet_user(
        certificate,
        certificate_signing_pubkeys,
        repositories,
        allow_for_blocked_users,
    )
    .await?;

    if &user.hw_pubkey != claims.hw_pubkey.as_inner() {
        return Err(WalletCertificateError::HwPubKeyMismatch);
    }

    Ok((user, claims, kid))
}

async fn sign_pin_pubkey<H>(
    pubkey: &VerifyingKey,
    key_identifier: &str,
    hsm: &H,
) -> Result<Vec<u8>, WalletCertificateError>
where
    H: Hsm<Error = HsmError>,
{
    let pin_pubkey = pubkey
        .to_public_key_der()
        .map_err(|error| WalletCertificateError::PinPubKeyDecoding(Box::new(error)))?;

    let signature = hsm.sign_hmac(key_identifier, pin_pubkey.as_bytes()).await?;

    Ok(signature)
}

async fn verify_pin_pubkey<H>(
    pubkey: &VerifyingKey,
    pin_pubkey_hash: Vec<u8>,
    key_identifier: &str,
    hsm: &H,
) -> Result<(), WalletCertificateError>
where
    H: Hsm<Error = HsmError>,
{
    let pin_pubkey = pubkey
        .to_public_key_der()
        .map_err(|error| WalletCertificateError::PinPubKeyDecoding(Box::new(error)))?;

    hsm.verify_hmac(key_identifier, pin_pubkey.as_bytes(), pin_pubkey_hash)
        .await?;

    Ok(())
}

#[cfg(any(test, feature = "test"))]
pub mod mock {
    use std::sync::LazyLock;

    use crypto::kid::Kid;
    use hsm::model::encrypted::Encrypted;
    use hsm::model::encrypter::Encrypter;
    use hsm::model::test::MockHsm;
    use hsm::model::test::TestHsm;
    use hsm::service::HsmError;
    use hsm::service::test::AesKeyUsage;
    use p256::ecdsa::SigningKey;
    use p256::ecdsa::VerifyingKey;
    use p256::elliptic_curve::Generate;

    use crate::keys::certificate_signing_key_identifier;
    use crate::keys::pin_hmac_key_identifier;
    use crate::keys::pin_pubkey_encryption_key_identifier;
    use crate::keys::revocation_code_key_identifiers;

    pub static CERTIFICATE_KID: LazyLock<Kid> = LazyLock::new(|| Kid::try_new("0").unwrap());
    pub static ENCRYPTION_KID: LazyLock<Kid> = LazyLock::new(|| Kid::try_new("0").unwrap());

    pub static REVOCATION_CODE_ENCRYPTION_KID: LazyLock<Kid> =
        LazyLock::new(|| Kid::try_new("revocation_code_key").unwrap());

    pub async fn setup_hsm() -> MockHsm<HsmError> {
        let hsm = MockHsm::default();
        hsm.generate_generic_secret_key(&certificate_signing_key_identifier(&CERTIFICATE_KID))
            .await
            .unwrap();
        hsm.generate_generic_secret_key(&pin_hmac_key_identifier(&CERTIFICATE_KID))
            .await
            .unwrap();
        generate_revocation_code_keys(&hsm, &REVOCATION_CODE_ENCRYPTION_KID).await;
        hsm
    }

    pub async fn generate_revocation_code_keys(hsm: &MockHsm<HsmError>, kid: &Kid) {
        let key = revocation_code_key_identifiers(kid);
        hsm.generate_aes_key(&key.mac_key, AesKeyUsage::Cmac).await.unwrap();
        hsm.generate_aes_key(&key.encryption_key, AesKeyUsage::Encrypt)
            .await
            .unwrap();
    }

    #[derive(Clone)]
    pub struct WalletCertificateSetup {
        pub pin_privkey: SigningKey,
        pub pin_pubkey: VerifyingKey,
        pub encrypted_pin_pubkey: Encrypted<VerifyingKey>,
        pub signing_key: SigningKey,
        pub signing_pubkey: VerifyingKey,
    }

    impl WalletCertificateSetup {
        pub async fn new() -> Self {
            let pin_privkey = SigningKey::generate();
            let pin_pubkey = *pin_privkey.verifying_key();

            let signing_key = SigningKey::generate();
            let signing_pubkey = *signing_key.verifying_key();

            let encrypted_pin_pubkey = Encrypter::<VerifyingKey>::encrypt(
                &MockHsm::<HsmError>::default(),
                &pin_pubkey_encryption_key_identifier(&ENCRYPTION_KID),
                pin_pubkey,
            )
            .await
            .unwrap();

            Self {
                pin_privkey,
                pin_pubkey,
                encrypted_pin_pubkey,
                signing_key,
                signing_pubkey,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::time::Duration;

    use chrono::Utc;
    use crypto::keys::PublicKey;
    use crypto::trust_anchor::TrustAnchors;
    use crypto::utils::random_bytes;
    use hsm::model::encrypted::Encrypted;
    use hsm::model::encrypted::SivEncrypted;
    use hsm::model::encrypter::Encrypter;
    use hsm::model::test::MockHsm;
    use hsm::service::HsmError;
    use jwt::KeyWithKid;
    use p256::ecdsa::SigningKey;
    use p256::ecdsa::VerifyingKey;
    use p256::elliptic_curve::Generate;
    use token_status_list::status_list_service::mock::MockStatusListService;
    use utils::generator::mock::MockTimeGenerator;
    use wallet_provider_domain::keys::KidPair;
    use wallet_provider_domain::model::wallet_user::WalletUserState;
    use wallet_provider_domain::model::wallet_user::WithKid;
    use wallet_provider_persistence::repositories::mock::WalletUserTestRepo;

    use crate::account_server::UserState;
    use crate::account_server::mock::user_state;
    use crate::flags::mock::StubWalletFlags;
    use crate::instructions::PinCheckOptions;
    use crate::keys::pin_hmac_key_identifier;
    use crate::keys::pin_pubkey_encryption_key_identifier;
    use crate::wallet_certificate::mock;
    use crate::wallet_certificate::mock::setup_hsm;
    use crate::wallet_certificate::new_wallet_certificate;
    use crate::wallet_certificate::parse_and_verify_wallet_cert_using_hw_pubkey;
    use crate::wallet_certificate::sign_pin_pubkey;
    use crate::wallet_certificate::verify_pin_pubkey;
    use crate::wallet_certificate::verify_wallet_certificate;

    fn init_user_state(
        hw_pubkey: VerifyingKey,
        encrypted_pin_pubkey: Encrypted<VerifyingKey>,
        hsm: MockHsm<HsmError>,
    ) -> UserState<WalletUserTestRepo, StubWalletFlags, MockHsm<HsmError>, SigningKey, MockStatusListService> {
        user_state(
            WalletUserTestRepo {
                hw_pubkey,
                encrypted_pin_pubkey,
                previous_encrypted_pin_pubkey: None,
                challenge: None,
                instruction_sequence_number: 42,
                apple_assertion_counter: None,
                state: WalletUserState::Active,
                encrypted_revocation_code: WithKid {
                    value: SivEncrypted::dangerous_from_storage(random_bytes(32)),
                    kid: mock::REVOCATION_CODE_ENCRYPTION_KID.clone(),
                },
                revocation_registration: None,
                flags: Default::default(),
            },
            StubWalletFlags::default(),
            hsm,
            mock::ENCRYPTION_KID.clone(),
            TrustAnchors::empty(),
            MockStatusListService::default(),
        )
    }

    #[tokio::test]
    async fn sign_verify_pin_pubkey() {
        let setup = mock::WalletCertificateSetup::new().await;
        let hsm = setup_hsm().await;

        let signed = sign_pin_pubkey(
            &setup.signing_pubkey,
            &pin_hmac_key_identifier(&mock::CERTIFICATE_KID),
            &hsm,
        )
        .await
        .unwrap();

        verify_pin_pubkey(
            &setup.signing_pubkey,
            signed,
            &pin_hmac_key_identifier(&mock::CERTIFICATE_KID),
            &hsm,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn verify_new_wallet_certificate() {
        let setup = mock::WalletCertificateSetup::new().await;
        let hsm = setup_hsm().await;
        let hw_pubkey = *SigningKey::generate().verifying_key();

        let wallet_certificate = new_wallet_certificate(
            String::from("issuer_1"),
            &mock::CERTIFICATE_KID,
            &setup.signing_key,
            "wallet_id_1".to_owned().into(),
            hw_pubkey,
            &setup.pin_pubkey,
            Duration::from_secs(60),
            &hsm,
            &MockTimeGenerator::default(),
        )
        .await
        .unwrap();

        let user_state = init_user_state(hw_pubkey, setup.encrypted_pin_pubkey, hsm);

        verify_wallet_certificate(
            &wallet_certificate,
            &HashMap::from([(
                setup.signing_key.kid().try_into().unwrap(),
                PublicKey::from(setup.signing_pubkey),
            )]),
            &KidPair {
                current: mock::ENCRYPTION_KID.clone(),
                previous: None,
            },
            PinCheckOptions::default(),
            |wallet_user| wallet_user.encrypted_pin_pubkey.clone(),
            &user_state,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn wrong_hw_key_should_not_validate() {
        let setup = mock::WalletCertificateSetup::new().await;
        let hsm = setup_hsm().await;
        let hw_pubkey = *SigningKey::generate().verifying_key();

        let wallet_certificate = new_wallet_certificate(
            String::from("issuer_1"),
            &mock::CERTIFICATE_KID,
            &setup.signing_key,
            "wallet_id_1".to_owned().into(),
            hw_pubkey,
            &setup.pin_pubkey,
            Duration::from_secs(60),
            &hsm,
            &MockTimeGenerator::default(),
        )
        .await
        .unwrap();

        verify_wallet_certificate(
            &wallet_certificate,
            &HashMap::from([(
                setup.signing_key.kid().try_into().unwrap(),
                PublicKey::from(setup.signing_pubkey),
            )]),
            &KidPair {
                current: mock::ENCRYPTION_KID.clone(),
                previous: None,
            },
            PinCheckOptions::default(),
            |wallet_user| wallet_user.encrypted_pin_pubkey.clone(),
            &init_user_state(
                *SigningKey::generate().verifying_key(),
                setup.encrypted_pin_pubkey,
                setup_hsm().await,
            ),
        )
        .await
        .expect_err("certificate with incorrect hardware key should not validate");
    }

    #[tokio::test]
    async fn wrong_pin_key_should_not_validate() {
        let setup = mock::WalletCertificateSetup::new().await;
        let hsm = setup_hsm().await;
        let hw_pubkey = *SigningKey::generate().verifying_key();

        let wallet_certificate = new_wallet_certificate(
            String::from("issuer_1"),
            &mock::CERTIFICATE_KID,
            &setup.signing_key,
            "wallet_id_1".to_owned().into(),
            hw_pubkey,
            &setup.pin_pubkey,
            Duration::from_secs(60),
            &hsm,
            &MockTimeGenerator::default(),
        )
        .await
        .unwrap();

        let other_encrypted_pin_pubkey = Encrypter::<VerifyingKey>::encrypt(
            &MockHsm::<HsmError>::default(),
            &pin_pubkey_encryption_key_identifier(&mock::ENCRYPTION_KID),
            *SigningKey::generate().verifying_key(),
        )
        .await
        .unwrap();

        let user_state = init_user_state(
            *SigningKey::generate().verifying_key(),
            other_encrypted_pin_pubkey,
            setup_hsm().await,
        );

        verify_wallet_certificate(
            &wallet_certificate,
            &HashMap::from([(
                setup.signing_key.kid().try_into().unwrap(),
                PublicKey::from(setup.signing_pubkey),
            )]),
            &KidPair {
                current: mock::ENCRYPTION_KID.clone(),
                previous: None,
            },
            PinCheckOptions::default(),
            |wallet_user| wallet_user.encrypted_pin_pubkey.clone(),
            &user_state,
        )
        .await
        .expect_err("certificate with incorrect PIN key HMAC should not validate");
    }

    #[tokio::test]
    async fn verify_new_wallet_certificate_for_hw_key_only() {
        let setup = mock::WalletCertificateSetup::new().await;
        let hsm = setup_hsm().await;
        let hw_pubkey = *SigningKey::generate().verifying_key();

        let wallet_certificate = new_wallet_certificate(
            String::from("issuer_1"),
            &mock::CERTIFICATE_KID,
            &setup.signing_key,
            "wallet_id_1".to_owned().into(),
            hw_pubkey,
            &setup.pin_pubkey,
            Duration::from_secs(60),
            &hsm,
            &MockTimeGenerator::default(),
        )
        .await
        .unwrap();

        let user_state = init_user_state(hw_pubkey, setup.encrypted_pin_pubkey, hsm);

        parse_and_verify_wallet_cert_using_hw_pubkey(
            &wallet_certificate,
            &HashMap::from([(
                setup.signing_key.kid().try_into().unwrap(),
                PublicKey::from(setup.signing_pubkey),
            )]),
            false,
            &user_state.repositories,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn wrong_hw_key_should_not_validate_for_hw_key_only() {
        let setup = mock::WalletCertificateSetup::new().await;
        let hsm = setup_hsm().await;
        let hw_pubkey = *SigningKey::generate().verifying_key();

        let wallet_certificate = new_wallet_certificate(
            String::from("issuer_1"),
            &mock::CERTIFICATE_KID,
            &setup.signing_key,
            "wallet_id_1".to_owned().into(),
            hw_pubkey,
            &setup.pin_pubkey,
            Duration::from_secs(60),
            &hsm,
            &MockTimeGenerator::default(),
        )
        .await
        .unwrap();

        let user_state = init_user_state(
            *SigningKey::generate().verifying_key(),
            setup.encrypted_pin_pubkey,
            setup_hsm().await,
        );

        parse_and_verify_wallet_cert_using_hw_pubkey(
            &wallet_certificate,
            &HashMap::from([(
                setup.signing_key.kid().try_into().unwrap(),
                PublicKey::from(setup.signing_pubkey),
            )]),
            false,
            &user_state.repositories,
        )
        .await
        .expect_err("certificate with incorrect hardware key should not validate");
    }

    #[tokio::test]
    async fn expired_wallet_certificate_should_not_validate() {
        let setup = mock::WalletCertificateSetup::new().await;
        let hsm = setup_hsm().await;
        let hw_pubkey = *SigningKey::generate().verifying_key();

        // Sign the certificate with an `exp` that lies in the past
        let wallet_certificate = new_wallet_certificate(
            "issuer_1".to_owned(),
            &mock::CERTIFICATE_KID,
            &setup.signing_key,
            "wallet_id_1".to_owned().into(),
            hw_pubkey,
            &setup.pin_pubkey,
            Duration::from_secs(60),
            &hsm,
            &MockTimeGenerator::new(Utc::now() - Duration::from_secs(3600)),
        )
        .await
        .unwrap();

        let user_state = init_user_state(hw_pubkey, setup.encrypted_pin_pubkey, hsm);

        verify_wallet_certificate(
            &wallet_certificate,
            &HashMap::from([(
                setup.signing_key.kid().try_into().unwrap(),
                PublicKey::from(setup.signing_pubkey),
            )]),
            &KidPair {
                current: mock::ENCRYPTION_KID.clone(),
                previous: None,
            },
            PinCheckOptions::default(),
            |wallet_user| wallet_user.encrypted_pin_pubkey.clone(),
            &user_state,
        )
        .await
        .expect_err("expired certificate should not validate");
    }
}
