#![expect(clippy::too_many_arguments, reason = "Constructor")] // It seems impossible to set this only on the Constructor

use std::collections::HashMap;
use std::collections::HashSet;
use std::error::Error;
use std::time::Duration;

use android_attest::android_crl;
use android_attest::android_crl::GoogleRevocationListClient;
use android_attest::android_crl::RevocationStatusList;
use android_attest::certificate_chain::GoogleKeyAttestationError;
use android_attest::certificate_chain::verify_google_key_attestation_with_params;
use android_attest::play_integrity::client::PlayIntegrityClient;
use android_attest::play_integrity::client::PlayIntegrityError;
use android_attest::play_integrity::integrity_verdict::IntegrityVerdict;
use android_attest::play_integrity::verification::InstallationMethod;
use android_attest::play_integrity::verification::IntegrityVerdictVerificationError;
use android_attest::play_integrity::verification::VerifiedIntegrityVerdict;
use android_attest::root_public_key::RootPublicKey;
use android_attest::sig_alg::ECDSA_P256_SHA256_WITH_NULL_PARAMETERS;
use apple_app_attest::AppIdentifier;
use apple_app_attest::AssertionCounter;
use apple_app_attest::AttestationEnvironment;
use apple_app_attest::VerifiedAttestation;
use attestation_data::attributes::Attribute;
use attestation_data::attributes::Attributes;
use attestation_data::attributes::AttributesError;
use attestation_types::claim_path::ClaimPath;
use base64::prelude::*;
use chrono::DateTime;
use chrono::Utc;
use chrono::serde::ts_seconds;
use crypto::keys::AsPublicKeyRef;
use crypto::keys::PublicKey;
use crypto::keys::PublicKeyRef;
use crypto::keys::SecureEcdsaKey;
use crypto::kid::Kid;
use crypto::kid::KidError;
use crypto::server_keys::KeyPair;
use crypto::trust_anchor::TrustAnchors;
use derive_more::Constructor;
use derive_more::From;
use futures::TryFutureExt;
use futures::try_join;
use hsm::model::Hsm;
use hsm::model::encrypted::Encrypted;
use hsm::model::encrypter::Decrypter;
use hsm::model::encrypter::Encrypter;
use hsm::service::HsmError;
use itertools::Itertools;
use jwt::JwtSub;
use jwt::JwtTyp;
use jwt::PublicKeyByKid;
use jwt::SignedJwt;
use jwt::UnverifiedJwt;
use jwt::error::JwkConversionError;
use jwt::error::JwtParseError;
use jwt::error::JwtSignError;
use jwt::error::JwtVerifyError;
use jwt::headers::HeaderWithKid;
use p256::ecdsa::VerifyingKey;
use p256::ecdsa::signature::Verifier;
use p256::elliptic_curve::pkcs8::DecodePublicKey;
use rustls_pki_types::CertificateDer;
use rustls_pki_types::TrustAnchor;
use sd_jwt::sd_jwt::VerifiedSdJwt;
use semver::Version;
use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_with::base64::Base64;
use serde_with::serde_as;
use token_status_list::status_list_service::StatusListService;
use tracing::debug;
use tracing::warn;
use url::Url;
use utils::generator::Generator;
use utils::vec_at_least::IntoNonEmptyIterator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use uuid::Uuid;
use wallet_account::RevocationCode;
use wallet_account::messages::errors::AccountRevokedData;
use wallet_account::messages::errors::IncorrectPinData;
use wallet_account::messages::errors::PinTimeoutData;
use wallet_account::messages::instructions::ChangePinRollback;
use wallet_account::messages::instructions::ChangePinStart;
use wallet_account::messages::instructions::HwSignedInstruction;
use wallet_account::messages::instructions::Instruction;
use wallet_account::messages::instructions::InstructionAndResult;
use wallet_account::messages::instructions::InstructionChallengeRequest;
use wallet_account::messages::instructions::InstructionResult;
use wallet_account::messages::instructions::InstructionResultClaims;
use wallet_account::messages::instructions::RefreshWalletCertificate;
use wallet_account::messages::instructions::StartPinRecovery;
use wallet_account::messages::instructions::StartPinRecoveryResult;
use wallet_account::messages::registration::Registration;
use wallet_account::messages::registration::RegistrationAttestation;
use wallet_account::messages::registration::WalletCertificate;
use wallet_account::signed::ChallengeResponse;
use wallet_account::signed::ChallengeResponsePayload;
use wallet_account::signed::SequenceNumberComparison;
use wallet_provider_domain::keys::KidPair;
use wallet_provider_domain::keys::UnknownKid;
use wallet_provider_domain::model::pin_policy::PinPolicyEvaluation;
use wallet_provider_domain::model::pin_policy::PinPolicyEvaluator;
use wallet_provider_domain::model::wallet_user::AndroidHardwareIdentifiers;
use wallet_provider_domain::model::wallet_user::InstructionChallenge;
use wallet_provider_domain::model::wallet_user::RecoveryCode;
use wallet_provider_domain::model::wallet_user::WalletId;
use wallet_provider_domain::model::wallet_user::WalletUser;
use wallet_provider_domain::model::wallet_user::WalletUserAttestation;
use wallet_provider_domain::model::wallet_user::WalletUserAttestationCreate;
use wallet_provider_domain::model::wallet_user::WalletUserCreate;
use wallet_provider_domain::model::wallet_user::WalletUserKey;
use wallet_provider_domain::model::wallet_user::WalletUserKeys;
use wallet_provider_domain::model::wallet_user::WalletUserState;
use wallet_provider_domain::model::wallet_user::WithKid;
use wallet_provider_domain::repository::Committable;
use wallet_provider_domain::repository::PersistenceError;
use wallet_provider_domain::repository::TransactionStarter;
use wallet_provider_domain::repository::WalletUserRepository;
use wallet_provider_domain::repository::commit_on_error;
use webpki::ring::ECDSA_P256_SHA256;
use webpki::ring::ECDSA_P256_SHA384;
use webpki::ring::ECDSA_P384_SHA256;
use webpki::ring::ECDSA_P384_SHA384;
use webpki::ring::RSA_PKCS1_2048_8192_SHA256;
use webpki::ring::RSA_PKCS1_2048_8192_SHA384;
use webpki::ring::RSA_PKCS1_2048_8192_SHA512;
use webpki::ring::RSA_PKCS1_3072_8192_SHA384;
use wscd::payload::key_attestation::KeyAttestationSigningError;

use crate::flags::WalletFlags;
use crate::instructions::HandleInstruction;
use crate::instructions::PinChecks;
use crate::instructions::ValidateInstruction;
use crate::instructions::perform_issuance;
use crate::keys::InstructionResultSigningKey;
use crate::keys::WalletCertificateSigningKey;
use crate::keys::pin_pubkey_encryption_key_identifier;
use crate::pin_policy::PinRecoveryPinPolicy;
use crate::revocation::RevocationError;
use crate::revocation::encrypt_revocation_code;
use crate::status_list::KeyStorageStatusList;
use crate::wallet_certificate::new_wallet_certificate;
use crate::wallet_certificate::parse_and_verify_wallet_cert_using_hw_pubkey;
use crate::wallet_certificate::verify_wallet_certificate;
use crate::wia_issuer::WiaIssuer;

#[derive(Debug, thiserror::Error, strum::IntoStaticStr)]
pub enum ChallengeError {
    #[error("challenge signing error: {0}")]
    ChallengeSigning(#[from] JwtSignError),

    #[error("could not store challenge: {0}")]
    Storage(#[from] PersistenceError),

    #[error("challenge message validation error: {0}")]
    Validation(#[from] wallet_account::error::DecodeError),

    #[error("wallet certificate validation error: {0}")]
    WalletCertificate(#[from] WalletCertificateError),

    #[error("instruction sequence number validation failed")]
    SequenceNumberValidation,

    #[error("account is revoked with data: {0:?}")]
    AccountIsRevoked(AccountRevokedData),

    #[error("wallet solution revoked")]
    WalletSolutionRevoked,
}

#[derive(Debug, thiserror::Error, strum::IntoStaticStr)]
pub enum WalletCertificateError {
    #[error("registration PIN public key decoding error: {0}")]
    PinPubKeyDecoding(#[source] Box<p256::pkcs8::spki::Error>),

    #[error("stored hardware public key does not match provided one")]
    HwPubKeyMismatch,

    #[error("stored pin public key does not match provided one")]
    PinPubKeyMismatch,

    #[error("validation failed: {0}")]
    Validation(#[source] JwtVerifyError),

    #[error("invalid key identifier in wallet certificate header: {0}")]
    InvalidKid(#[source] KidError),

    #[error("no registered wallet user found")]
    UserNotRegistered,

    #[error("registered wallet user blocked")]
    UserBlocked,

    #[error("could not retrieve registered wallet user: {0}")]
    Persistence(#[from] PersistenceError),

    #[error("hsm error: {0}")]
    HsmError(#[from] HsmError),

    #[error("wallet certificate JWT signing error: {0}")]
    JwtSigning(#[source] JwtSignError),

    #[error(transparent)]
    UnknownKid(#[from] UnknownKid),
}

#[derive(Debug, thiserror::Error)]
pub enum AndroidKeyAttestationError {
    #[error("could not decode public key from leaf certificate: {0}")]
    LeafPublicKey(#[source] Box<p256::pkcs8::spki::Error>),

    #[error("could not obtain Google certificate revocation list")]
    CrlClient,

    #[error("android key attestation verification failed: {0}")]
    Verification(#[from] GoogleKeyAttestationError),

    #[error("certificate chain contains at least one revoked certificate")]
    RevokedCertificates,
}

#[derive(Debug, thiserror::Error)]
pub enum AndroidAppAttestationError {
    #[error("could not decode integrity toking using Play Integrity API")]
    DecodeIntegrityToken,

    #[error("validation of integrity verdict failed: {0}")]
    IntegrityVerdict(#[source] IntegrityVerdictVerificationError),
}

#[derive(Debug, thiserror::Error, strum::IntoStaticStr)]
pub enum RegistrationError {
    #[error("registration challenge UTF-8 decoding error: {0}")]
    ChallengeDecoding(#[source] std::string::FromUtf8Error),

    #[error("registration challenge JWT parsing error: {0}")]
    ChallengeParsing(#[source] JwtParseError),

    #[error("registration challenge validation error: {0}")]
    ChallengeValidation(#[source] JwtVerifyError),

    #[error("validation of Apple key and/or app attestation failed: {0}")]
    AppleAttestation(#[from] apple_app_attest::AttestationError),

    #[error("validation of Google key attestation failed: {0}")]
    AndroidKeyAttestation(#[from] AndroidKeyAttestationError),

    #[error("validation of Google app attestation failed: {0}")]
    AndroidAppAttestation(#[from] AndroidAppAttestationError),

    #[error("registration message parsing error: {0}")]
    MessageParsing(#[source] wallet_account::error::DecodeError),

    #[error("registration message validation error: {0}")]
    MessageValidation(#[source] wallet_account::error::DecodeError),

    #[error("incorrect registration serial number (expected: {expected:?}, received: {received:?})")]
    SerialNumberMismatch { expected: u64, received: u64 },

    #[error("could not store certificate: {0}")]
    CertificateStorage(#[from] PersistenceError),

    #[error("registration PIN public key DER encoding error: {0}")]
    PinPubKeyEncoding(#[source] der::Error),

    #[error("wallet certificate validation error: {0}")]
    WalletCertificate(#[from] WalletCertificateError),

    #[error("hsm error: {0}")]
    HsmError(#[from] HsmError),

    #[error("wallet solution revoked")]
    WalletSolutionRevoked,
}

#[derive(Debug, thiserror::Error, strum::IntoStaticStr)]
pub enum InstructionError {
    #[error("wallet certificate validation error: {0}")]
    WalletCertificate(#[from] WalletCertificateError),

    #[error("instruction validation error: {0}")]
    Validation(#[from] InstructionValidationError),

    #[error("instruction validation pin error ({0:?})")]
    IncorrectPin(IncorrectPinData),

    #[error("instruction validation pin timeout ({0:?})")]
    PinTimeout(PinTimeoutData),

    #[error("account is blocked")]
    AccountBlocked,

    #[error("instruction result signing error: {0}")]
    Signing(#[source] JwtSignError),

    #[error("persistence error: {0}")]
    Storage(#[from] PersistenceError),

    #[error("hsm error: {0}")]
    HsmError(#[from] HsmError),

    #[error("WIA issuance: {0}")]
    WiaIssuance(#[source] Box<dyn Error + Send + Sync + 'static>),

    #[error("instruction referenced nonexisting key: {0}")]
    NonExistingKey(String),

    #[error("public key conversion error: {0}")]
    JwkConversion(#[from] JwkConversionError),

    #[error("could not sign OpenID4VCI key attestation: {0}")]
    KeyAttestationSigning(#[source] KeyAttestationSigningError),

    #[error("SD JWT error: {0}")]
    SdJwtError(#[from] sd_jwt::error::DecoderError),

    #[error("unknown PID attestation type: {0}")]
    UnknownPidAttestationType(String),

    #[error("recovery code missing from SD JWT")]
    MissingRecoveryCode,

    #[error("recovery code is invalid")]
    InvalidRecoveryCode,

    #[error("error converting claims into attributes invalid: {0}")]
    AttributesConversion(#[from] AttributesError),

    #[error("account is not eligible for transfer")]
    AccountNotTransferable,

    #[error("there is no account transfer in progress")]
    NoAccountTransferInProgress,

    #[error("wallet cannot be transferred between accounts having different recovery codes")]
    AccountTransferWalletsMismatch,

    #[error("the wallet transfer session is in an illegal state")]
    AccountTransferIllegalState,

    #[error("the wallet transfer session has been canceled")]
    AccountTransferCanceled,

    #[error(
        "cannot transfer wallets because of app version mismatch; source: {source_version}, destination: \
         {destination_version}"
    )]
    AppVersionMismatch {
        source_version: Version,
        destination_version: Version,
    },

    #[error("cannot recover PIN: received PID does not belong to this wallet account")]
    PinRecoveryAccountMismatch,

    #[error("could not obtain status claim, batch ID already exists in database: {0}")]
    StatusClaimBatchIdExists(Uuid),

    #[error("could not obtain status claim: {0}")]
    ObtainStatusClaim(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),

    #[error("recovery code is denied: {0}")]
    RecoveryCodeIsDenied(RecoveryCode),

    #[error("wallet solution revoked")]
    WalletSolutionRevoked,

    #[error("system revocation error: {0}")]
    SystemRevocationError(#[from] RevocationError),

    #[error("unsupported holder public key: {0:?}")]
    UnsupportedHolderPublicKey(Box<PublicKey>),

    #[error(transparent)]
    UnknownKid(#[from] UnknownKid),
}

#[derive(Debug, thiserror::Error, strum::IntoStaticStr)]
pub enum InstructionValidationError {
    #[error("instruction sequence number mismatch")]
    SequenceNumberMismatch,

    #[error("instruction challenge mismatch")]
    ChallengeMismatch,

    #[error("instruction challenge timeout")]
    ChallengeTimeout,

    #[error("instruction verification failed: {0}")]
    VerificationFailed(#[source] wallet_account::error::DecodeError),

    #[error("pin change is in progress")]
    PinChangeInProgress,

    #[error("pin recovery is in progress")]
    PinRecoveryInProgress,

    #[error("wallet transfer is in progress")]
    TransferInProgress,

    #[error("no wallet transfer is in progress")]
    NoTransferInProgress,

    #[error("account is transferred")]
    AccountIsTransferred,

    #[error("account is revoked with data: {0:?}")]
    AccountRevoked(AccountRevokedData),

    #[error("recovery code is missing")]
    MissingRecoveryCode,

    #[error("hsm error: {0}")]
    HsmError(#[from] HsmError),

    #[error("WIA already issued")]
    WiaAlreadyIssued,

    #[error("wallet requested creation of too many keys, requested {requested}, maximum: {maximum}")]
    TooManyKeysRequest { requested: usize, maximum: u16 },

    #[error("invalid key identifier for stored ciphertext: {0}")]
    InvalidKid(#[source] KidError),

    #[error(transparent)]
    UnknownKid(#[from] UnknownKid),
}

impl From<PinPolicyEvaluation> for InstructionError {
    fn from(value: PinPolicyEvaluation) -> Self {
        match value {
            PinPolicyEvaluation::Failed {
                attempts_left_in_round,
                is_final_round,
            } => InstructionError::IncorrectPin(IncorrectPinData {
                attempts_left_in_round,
                is_final_round,
            }),
            PinPolicyEvaluation::Timeout { timeout } | PinPolicyEvaluation::InTimeout { timeout } => {
                InstructionError::PinTimeout(PinTimeoutData {
                    time_left_in_ms: u64::try_from(timeout.num_milliseconds())
                        .expect("number of milliseconds in timeout cannot be negative"),
                })
            }
            PinPolicyEvaluation::BlockedPermanently => InstructionError::AccountBlocked,
            PinPolicyEvaluation::InPinRecovery => panic!("wrong PIN cannot happen during PIN recovery"),
        }
    }
}

/// Used as the challenge in the challenge-response protocol during wallet registration.
#[serde_as]
#[derive(Serialize, Deserialize, Debug)]
struct RegistrationChallengeClaims {
    /// Include a newly generated `wallet_id` in the challenge, so that a replayed challenge will result in a
    /// uniqueness constraint validation when writing the new registration to the database.
    wallet_id: WalletId,

    #[serde(with = "ts_seconds")]
    pub exp: DateTime<Utc>,

    /// Random bytes to serve as the actual challenge for the wallet to sign.
    #[serde_as(as = "Base64")]
    random: Vec<u8>,
}

impl JwtSub for RegistrationChallengeClaims {
    const SUB: &'static str = "registration_challenge";
}

impl JwtTyp for RegistrationChallengeClaims {}

pub struct AppleAttestationConfiguration {
    pub app_identifier: AppIdentifier,
    pub environment: AttestationEnvironment,
    pub trust_anchors: Vec<TrustAnchor<'static>>,
}

impl AppleAttestationConfiguration {
    pub fn new(
        team_identifier: String,
        bundle_identifier: String,
        environment: AttestationEnvironment,
        trust_anchors: Vec<TrustAnchor<'static>>,
    ) -> Self {
        let app_identifier = AppIdentifier::new(team_identifier, bundle_identifier);

        Self {
            app_identifier,
            environment,
            trust_anchors,
        }
    }
}

#[trait_variant::make(Send)]
pub trait GoogleCrlProvider {
    async fn get_crl(&self) -> Result<RevocationStatusList, android_crl::Error>;
}

impl GoogleCrlProvider for GoogleRevocationListClient {
    async fn get_crl(&self) -> Result<RevocationStatusList, android_crl::Error> {
        self.get().await
    }
}

#[trait_variant::make(Send)]
pub trait IntegrityTokenDecoder {
    type Error: Error + Send + Sync + 'static;

    async fn decode_token(&self, integrity_token: &str) -> Result<(IntegrityVerdict, String), Self::Error>;
}

impl IntegrityTokenDecoder for PlayIntegrityClient {
    type Error = PlayIntegrityError;

    async fn decode_token(&self, integrity_token: &str) -> Result<(IntegrityVerdict, String), Self::Error> {
        self.decode_token(integrity_token).await
    }
}

pub struct AndroidAttestationConfiguration {
    pub root_public_keys: Vec<RootPublicKey>,
    pub package_name: String,
    pub installation_method: InstallationMethod,
    pub certificate_hashes: HashSet<Vec<u8>>,
}

pub struct AccountServerKeys {
    pub current_certificate_signing_key: CurrentCertificateSigningKey,
    pub previous_certificate_signing_keys: HashMap<Kid, PreviousCertificateSigningKey>,
    pub pin_pubkey_encryption_kids: KidPair,
    pub revocation_code_kids: KidPair,
}

#[derive(Debug, Clone)]
pub struct CurrentCertificateSigningKey {
    pub kid: Kid,
    pub public_key: PublicKey,
}

/// View of certificate signing keys by KID: the current key never expires, previous keys return an
/// error once expired, and unknown kids yield `None`.
pub struct CertificateSigningKeysByKid<'a> {
    current: &'a CurrentCertificateSigningKey,
    previous: &'a HashMap<Kid, PreviousCertificateSigningKey>,
    now: DateTime<Utc>,
}

impl<'a> CertificateSigningKeysByKid<'a> {
    pub fn new(keys: &'a AccountServerKeys, time: &impl Generator<DateTime<Utc>>) -> Self {
        let now = time.generate();
        Self {
            current: &keys.current_certificate_signing_key,
            previous: &keys.previous_certificate_signing_keys,
            now,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("public key expired: {0}")]
pub struct KeyExpired(DateTime<Utc>);

impl<'a> PublicKeyByKid<'a> for CertificateSigningKeysByKid<'a> {
    type Key = PublicKeyRef<'a>;
    type Error = KeyExpired;

    fn find(&self, kid: &str) -> Result<Option<Self::Key>, Self::Error> {
        let kid = match Kid::try_from(kid) {
            Ok(kid) => kid,
            Err(_) => return Ok(None),
        };

        if kid == self.current.kid {
            return Ok(Some(self.current.public_key.as_public_key_ref()));
        }

        match self.previous.get(&kid) {
            Some(key) if key.exp > self.now => Ok(Some(key.certificate_public_key.as_public_key_ref())),
            Some(key) => Err(KeyExpired(key.exp)),
            None => Ok(None),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PreviousCertificateSigningKey {
    pub certificate_public_key: PublicKey,
    pub exp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, From)]
pub struct RecoveryCodeConfig(HashMap<String, VecNonEmpty<ClaimPath>>);

impl From<HashMap<String, VecNonEmpty<String>>> for RecoveryCodeConfig {
    fn from(config: HashMap<String, VecNonEmpty<String>>) -> RecoveryCodeConfig {
        RecoveryCodeConfig(
            config
                .into_iter()
                .map(|(vct, path)| (vct, path.into_nonempty_iter().map(ClaimPath::SelectByKey).collect()))
                .collect(),
        )
    }
}

impl RecoveryCodeConfig {
    pub fn extract_from_sd_jwt(&self, verified_sd_jwt: &VerifiedSdJwt) -> Result<RecoveryCode, InstructionError> {
        self.0
            .get(&verified_sd_jwt.claims().vct)
            .map(|path| {
                let disclosed_attributes: Attributes = verified_sd_jwt.decoded_claims()?.try_into()?;
                match disclosed_attributes.get(path).expect("constructed claim_path invalid") {
                    Some(Attribute::Text(recovery_code)) => Ok(recovery_code.to_owned().into()),
                    _ => Err(InstructionError::MissingRecoveryCode),
                }
            })
            .unwrap_or_else(|| {
                Err(InstructionError::UnknownPidAttestationType(
                    verified_sd_jwt.claims().vct.clone(),
                ))
            })
    }
}

#[derive(Constructor)]
pub struct AccountServer<GRC = GoogleRevocationListClient, PIC = PlayIntegrityClient> {
    pub name: String,
    instruction_challenge_timeout: Duration,
    wallet_certificate_validity: Duration,
    pub keys: AccountServerKeys,
    recovery_code_paths: RecoveryCodeConfig,
    pub apple_config: AppleAttestationConfiguration,
    pub android_config: AndroidAttestationConfiguration,
    google_crl_client: GRC,
    play_integrity_client: PIC,
}

pub struct UserState<R, F, H, K, S> {
    pub repositories: R,
    pub flags: F,
    pub wallet_user_hsm: H,
    pub wia_issuer: WiaIssuer<K>,
    pub wia_status_tracking_validity: Duration,
    pub key_attestation_key_pair: KeyPair<K>,
    pub key_attestation_certification: Url,
    pub key_storage_status_tracking_validity: Duration,
    pub attestation_wrapping_kids: KidPair,
    pub pid_issuer_trust_anchors: TrustAnchors,
    pub wia_status_list: S,
    pub key_storage_status_list: KeyStorageStatusList<K, F>,
}

impl<GRC, PIC> AccountServer<GRC, PIC> {
    /// Generate challenge bytes that the wallet must include in the registration `ChallengeResponse` and are fully
    /// opaque to the wallet. The Wallet Provider can statelessly validate this challenge by decoding it as a JWT and
    /// verifying it using the Wallet Provider's certificate signing public key. This prevents it from having to write
    /// challenge nonces to its database as a result of calls to an unauthenticated endpoint.
    pub async fn registration_challenge<T, R, F, H, S>(
        &self,
        certificate_signing_key: &impl WalletCertificateSigningKey,
        user_state: &UserState<R, F, H, impl SecureEcdsaKey, S>,
        time: &impl Generator<DateTime<Utc>>,
    ) -> Result<Vec<u8>, ChallengeError>
    where
        T: Committable,
        R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
        F: WalletFlags,
    {
        if user_state.flags.solution_is_revoked() {
            return Err(ChallengeError::WalletSolutionRevoked);
        }

        let challenge = SignedJwt::sign_with_sub_and_kid(
            RegistrationChallengeClaims {
                wallet_id: crypto::utils::random_string(32).into(),
                random: crypto::utils::random_bytes(32),
                exp: time.generate() + Duration::from_secs(60),
            },
            certificate_signing_key,
        )
        .await
        .map_err(ChallengeError::ChallengeSigning)?
        .as_ref()
        .serialization()
        .as_bytes()
        .to_vec();
        Ok(challenge)
    }

    pub async fn register<T, R, F, H, S>(
        &self,
        certificate_signing_key: &impl WalletCertificateSigningKey,
        registration_message: ChallengeResponse<Registration>,
        user_state: &UserState<R, F, H, impl SecureEcdsaKey, S>,
        time: &impl Generator<DateTime<Utc>>,
    ) -> Result<(WalletCertificate, RevocationCode), RegistrationError>
    where
        GRC: GoogleCrlProvider,
        PIC: IntegrityTokenDecoder,
        T: Committable,
        R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
        F: WalletFlags,
        H: Encrypter<VerifyingKey, Error = HsmError> + Hsm<Error = HsmError>,
    {
        if user_state.flags.solution_is_revoked() {
            return Err(RegistrationError::WalletSolutionRevoked);
        }

        debug!("Parsing message to lookup public keys");

        // We don't have the public keys yet against which to verify the message, as those are contained within the
        // message (like in X509 certificate requests). So first parse it to grab the public keys from it.
        let unverified = registration_message
            .dangerous_parse_unverified()
            .map_err(RegistrationError::MessageParsing)?;

        debug!("Verifying challenge and extracting wallet id");

        // Verify that this Wallet Provider originated the registration challenge, then extract the `wallet_id` that was
        // generated as part of this challenge. As a form of replay protection, this will cause a uniqueness constraint
        // violation when writing the registration to the database below, should the Wallet Provider receive any
        // subsequent registration using the exact same challenge.
        let challenge = &unverified.challenge;
        let wallet_id =
            Self::verify_registration_challenge(&CertificateSigningKeysByKid::new(&self.keys, time), challenge)?
                .wallet_id;

        debug!("Validating attestation and checking signed registration against the provided hardware and pin keys");

        let attestation_timestamp = time.generate();
        let challenge_hash = crypto::utils::sha256(challenge);
        let sequence_number_comparison = SequenceNumberComparison::EqualTo(0);
        let pin_pubkey = unverified.payload.pin_pubkey.into_inner();

        let (hw_pubkey, attestation) = match unverified.payload.attestation {
            RegistrationAttestation::Apple { data } => {
                debug!("Validating Apple key and app attestation");

                let (_, hw_pubkey) = VerifiedAttestation::parse_and_verify_with_time(
                    &data,
                    &self.apple_config.trust_anchors,
                    attestation_timestamp,
                    &challenge_hash,
                    &self.apple_config.app_identifier,
                    self.apple_config.environment,
                )?;

                debug!("Checking registration signatures");

                let attestation = registration_message
                    .parse_and_verify_apple(
                        challenge,
                        sequence_number_comparison,
                        &hw_pubkey,
                        &self.apple_config.app_identifier,
                        AssertionCounter::default(),
                        &pin_pubkey,
                    )
                    .map(|(_, assertion_counter)| WalletUserAttestationCreate::Apple {
                        data,
                        assertion_counter,
                    })
                    .map_err(RegistrationError::MessageValidation)?;

                (hw_pubkey, attestation)
            }
            RegistrationAttestation::Google {
                certificate_chain,
                integrity_token,
            } => {
                debug!("Validating Android key attestation");

                // Verify the certificate chain according to the google key attestation verification rules
                let crl = self.google_crl_client.get_crl().await.map_err(|error| {
                    warn!("could not obtain Google certificate revocation list: {0}", error);

                    AndroidKeyAttestationError::CrlClient
                })?;
                let attested_key_chain = certificate_chain
                    .as_ref()
                    .iter()
                    .map(|cert| CertificateDer::from_slice(cert))
                    .collect::<Vec<_>>();

                let supported_sig_algs = vec![
                    ECDSA_P256_SHA256,
                    ECDSA_P256_SHA256_WITH_NULL_PARAMETERS,
                    ECDSA_P256_SHA384,
                    ECDSA_P384_SHA256,
                    ECDSA_P384_SHA384,
                    RSA_PKCS1_2048_8192_SHA256,
                    RSA_PKCS1_2048_8192_SHA384,
                    RSA_PKCS1_2048_8192_SHA512,
                    RSA_PKCS1_3072_8192_SHA384,
                ];

                let (leaf_certificate, key_attestation) = verify_google_key_attestation_with_params(
                    &attested_key_chain,
                    &self.android_config.root_public_keys,
                    &crl,
                    &challenge_hash,
                    &supported_sig_algs,
                    attestation_timestamp,
                )
                .map_err(|error| match error {
                    GoogleKeyAttestationError::RevokedCertificates(revocation_log) => {
                        warn!(
                            "found revoked certificates while verifying Android attested key certificate chain: {}",
                            revocation_log.join(" ")
                        );
                        AndroidKeyAttestationError::RevokedCertificates
                    }
                    error => {
                        warn!(
                            "rejected Android attested key because: '{error}', certificate chain: ['{0}']",
                            certificate_chain.iter().map(|c| BASE64_STANDARD.encode(c)).join("', '")
                        );
                        AndroidKeyAttestationError::Verification(error)
                    }
                })?;

                // Extract the leaf certificate's verifying key
                let hw_pubkey = VerifyingKey::from_public_key_der(leaf_certificate.public_key().raw)
                    .map_err(|error| AndroidKeyAttestationError::LeafPublicKey(Box::new(error)))?;

                debug!("Validating Android app attestation");

                let (integrity_verdict, integrity_verdict_json) = self
                    .play_integrity_client
                    .decode_token(&integrity_token)
                    .await
                    .map_err(|error| {
                        warn!("Could not decode integrity token using Play Integrity API: {0}", error);

                        AndroidAppAttestationError::DecodeIntegrityToken
                    })?;

                let request_hash = BASE64_STANDARD.encode(challenge_hash);

                #[cfg(feature = "spoof_integrity_verdict_hash")]
                let integrity_verdict = {
                    use android_attest::play_integrity::integrity_verdict::RequestDetails;

                    warn!("Spoofing Android integrity verdict request hash");

                    IntegrityVerdict {
                        request_details: RequestDetails {
                            request_hash: request_hash.clone(),
                            ..integrity_verdict.request_details
                        },
                        ..integrity_verdict
                    }
                };

                let _ = VerifiedIntegrityVerdict::verify_with_time(
                    integrity_verdict,
                    &self.android_config.package_name,
                    &request_hash,
                    &self.android_config.certificate_hashes,
                    self.android_config.installation_method,
                    attestation_timestamp,
                )
                .map_err(|error| {
                    warn!(
                        "rejected Android app attestation with integrity verdict: '{0}', cause: '{error}'",
                        integrity_verdict_json,
                    );
                    AndroidAppAttestationError::IntegrityVerdict(error)
                })?;

                debug!("Checking registration signatures");

                let attestation = registration_message
                    .parse_and_verify_google(challenge, sequence_number_comparison, &hw_pubkey, &pin_pubkey)
                    .map(|_| WalletUserAttestationCreate::Android {
                        certificate_chain: certificate_chain.into_inner(),
                        integrity_verdict_json,
                        identifiers: AndroidHardwareIdentifiers {
                            brand: key_attestation.hardware_enforced.attestation_id_brand,
                            model: key_attestation.hardware_enforced.attestation_id_model,
                            os_version: key_attestation.hardware_enforced.os_version,
                            os_patch_level: key_attestation.hardware_enforced.os_patch_level,
                        },
                    })
                    .map_err(RegistrationError::MessageValidation)?;

                (hw_pubkey, attestation)
            }
        };

        debug!("Starting database transaction");

        let revocation_code = RevocationCode::new_random();
        let pin_pubkey_encryption_key_identifier =
            pin_pubkey_encryption_key_identifier(&self.keys.pin_pubkey_encryption_kids.current);

        let (tx, encrypted_pin_pubkey, encrypted_revocation_code) = try_join!(
            user_state
                .repositories
                .begin_transaction()
                .map_err(RegistrationError::from),
            Encrypter::encrypt(
                &user_state.wallet_user_hsm,
                &pin_pubkey_encryption_key_identifier,
                pin_pubkey,
            )
            .map_err(RegistrationError::from),
            encrypt_revocation_code(
                &user_state.wallet_user_hsm,
                &self.keys.revocation_code_kids.current,
                &revocation_code,
            )
            .map_err(RegistrationError::from),
        )?;

        debug!("Creating new wallet user");

        let uuid = user_state
            .repositories
            .create_wallet_user(
                &tx,
                WalletUserCreate {
                    wallet_id: wallet_id.clone(),
                    hw_pubkey,
                    encrypted_pin_pubkey: WithKid {
                        value: encrypted_pin_pubkey,
                        kid: self.keys.pin_pubkey_encryption_kids.current.clone(),
                    },
                    attestation_date_time: attestation_timestamp,
                    attestation,
                    encrypted_revocation_code,
                },
            )
            .await?;

        debug!("Generating new wallet certificate for user {}", uuid);

        let wallet_certificate = new_wallet_certificate(
            self.name.clone(),
            &self.keys.current_certificate_signing_key.kid,
            certificate_signing_key,
            wallet_id,
            hw_pubkey,
            &pin_pubkey,
            self.wallet_certificate_validity,
            &user_state.wallet_user_hsm,
            time,
        )
        .await?;

        tx.commit().await?;

        Ok((wallet_certificate, revocation_code))
    }

    pub async fn instruction_challenge<T, R, F, H, S>(
        &self,
        challenge_request: InstructionChallengeRequest,
        time_generator: &impl Generator<DateTime<Utc>>,
        user_state: &UserState<R, F, H, impl SecureEcdsaKey, S>,
    ) -> Result<Vec<u8>, ChallengeError>
    where
        T: Committable,
        R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
        F: WalletFlags,
        H: Decrypter<VerifyingKey, Error = HsmError> + Hsm<Error = HsmError>,
    {
        if user_state.flags.solution_is_revoked() {
            return Err(ChallengeError::WalletSolutionRevoked);
        }

        debug!("Parse certificate and retrieving wallet user");

        // Some instructions are allowed for blocked users - but since the user is requesting a challenge,
        // they haven't sent the instruction yet. So we can't yet make that distinction. So requesting a
        // challenge has to be allowed for all instructions.
        // Rejecting blocked users when appropriate, i.e., passing `false` here, will therefore have to be
        // done when handling the instruction.
        let allow_blocked = true;

        let (user, claims, _) = parse_and_verify_wallet_cert_using_hw_pubkey(
            &challenge_request.certificate,
            &CertificateSigningKeysByKid::new(&self.keys, time_generator),
            allow_blocked,
            &user_state.repositories,
        )
        .await?;

        debug!("Parsing and verifying challenge request for user {}", user.id);

        if let Some(revocation) = &user.revocation_registration {
            return Err(ChallengeError::AccountIsRevoked(AccountRevokedData {
                revocation_reason: revocation.reason,
                can_register_new_account: !user.recovery_code_is_denied,
            }));
        }

        let sequence_number_comparison = SequenceNumberComparison::LargerThan(user.instruction_sequence_number);
        let (request, assertion_counter) = match user.attestation {
            WalletUserAttestation::Apple { assertion_counter } => challenge_request
                .request
                .parse_and_verify_apple(
                    &claims.wallet_id,
                    sequence_number_comparison,
                    &user.hw_pubkey,
                    &self.apple_config.app_identifier,
                    assertion_counter,
                )
                .map(|(request, assertion_counter)| (request, Some(assertion_counter))),
            // TODO (PVW-5293): Block a device if its attestations match an entry in the deny list.
            WalletUserAttestation::Android { .. } => challenge_request
                .request
                .parse_and_verify_google(&claims.wallet_id, sequence_number_comparison, &user.hw_pubkey)
                .map(|request| (request, None)),
        }?;

        // In case of the `StartPinRecovery` instruction, the user has used a new PIN that does not match
        // the HMAC of the old PIN in the user's certificate. Since the user is requesting a challenge,
        // we don't yet know which instruction they are going to send. So we should not enforce here that
        // the user's PIN key matches the PIN HMAC in the certificate. This is enforced during instruction
        // validation, where appropriate.

        debug!("Challenge request valid, persisting generated challenge and incremented sequence number");
        let challenge = InstructionChallenge {
            bytes: crypto::utils::random_bytes(32),
            expiration_date_time: time_generator.generate() + self.instruction_challenge_timeout,
        };

        debug!("Starting database transaction");
        let tx = user_state.repositories.begin_transaction().await?;

        user_state
            .repositories
            .update_instruction_challenge_and_sequence_number(
                &tx,
                &user.wallet_id,
                challenge.clone(),
                request.sequence_number,
            )
            .await?;

        // If for some reason the update of the apple assertion counter fails, we still want to persist the update of
        // the instruction counter and sequence number.
        let (tx, _) = commit_on_error::<T, _, (), ChallengeError>(tx, async |tx| {
            if let Some(assertion_counter) = assertion_counter {
                user_state
                    .repositories
                    .update_apple_assertion_counter(tx, &user.wallet_id, assertion_counter)
                    .await?;
            }
            Ok(())
        })
        .await?;

        tx.commit().await?;

        debug!("Responding with generated challenge");
        Ok(challenge.bytes)
    }

    pub async fn handle_instruction<T, R, I, IR, G, H>(
        &self,
        instruction: Instruction<I>,
        instruction_result_signing_key: &impl InstructionResultSigningKey,
        generators: &G,
        pin_policy: &impl PinPolicyEvaluator,
        user_state: &UserState<R, impl WalletFlags, H, impl SecureEcdsaKey, impl StatusListService>,
    ) -> Result<InstructionResult<IR>, InstructionError>
    where
        T: Committable,
        R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
        I: HandleInstruction<Result = IR>
            + InstructionAndResult
            + ValidateInstruction
            + PinChecks
            + Serialize
            + DeserializeOwned,
        IR: Serialize + DeserializeOwned,
        G: Generator<Uuid> + Generator<DateTime<Utc>>,
        H: Hsm<Error = HsmError>
            + Decrypter<VerifyingKey, Error = HsmError>
            + Encrypter<VerifyingKey, Error = HsmError>,
    {
        if user_state.flags.solution_is_revoked() {
            return Err(InstructionError::WalletSolutionRevoked);
        }

        let (wallet_user, instruction_payload, _) = self
            .verify_and_extract_instruction(instruction, generators, pin_policy, user_state, |wallet_user| {
                wallet_user.encrypted_pin_pubkey.clone()
            })
            .await?;

        let instruction_result = instruction_payload
            .handle(&wallet_user, generators, user_state, &self.recovery_code_paths)
            .await?;

        self.sign_instruction_result(instruction_result_signing_key, instruction_result, generators)
            .await
    }

    pub async fn handle_hw_signed_instruction<T, R, I, IR, G, H>(
        &self,
        instruction: HwSignedInstruction<I>,
        instruction_result_signing_key: &impl InstructionResultSigningKey,
        generators: &G,
        user_state: &UserState<R, impl WalletFlags, H, impl SecureEcdsaKey, impl StatusListService>,
    ) -> Result<InstructionResult<IR>, InstructionError>
    where
        T: Committable,
        R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
        I: HandleInstruction<Result = IR> + InstructionAndResult + ValidateInstruction + Serialize + DeserializeOwned,
        IR: Serialize + DeserializeOwned,
        G: Generator<Uuid> + Generator<DateTime<Utc>>,
        H: Hsm<Error = HsmError> + Encrypter<VerifyingKey, Error = HsmError>,
    {
        if user_state.flags.solution_is_revoked() {
            return Err(InstructionError::WalletSolutionRevoked);
        }

        let (wallet_user, _, _) = parse_and_verify_wallet_cert_using_hw_pubkey(
            &instruction.certificate,
            &CertificateSigningKeysByKid::new(&self.keys, generators),
            false,
            &user_state.repositories,
        )
        .await?;

        debug!(
            "Starting database transaction and instruction handling process for user {}",
            &wallet_user.id
        );

        let tx = user_state.repositories.begin_transaction().await?;

        debug!("Clearing instruction challenge");

        user_state
            .repositories
            .clear_instruction_challenge(&tx, &wallet_user.wallet_id)
            .await?;

        // Even if the following fails, we still want to persist clearing the instruction challenge.
        let (tx, instruction_payload) = commit_on_error::<_, _, _, InstructionError>(tx, async |tx: &T| {
            debug!("Verifying instruction");

            let verification_result = self.verify_hw_signed_instruction(&instruction, &wallet_user, generators);

            match verification_result {
                Ok((challenge_response_payload, assertion_counter)) => {
                    debug!("Instruction successfully verified, validating instruction");

                    challenge_response_payload.payload.validate_instruction(&wallet_user)?;

                    Self::update_instruction_counters(
                        tx,
                        &wallet_user,
                        &user_state.repositories,
                        challenge_response_payload.sequence_number,
                        assertion_counter,
                    )
                    .await?;

                    Ok(challenge_response_payload.payload)
                }
                Err(validation_error) => Err(InstructionError::Validation(validation_error)),
            }
        })
        .await?;

        tx.commit().await?;

        let instruction_result = instruction_payload
            .handle(&wallet_user, generators, user_state, &self.recovery_code_paths)
            .await?;

        self.sign_instruction_result(instruction_result_signing_key, instruction_result, generators)
            .await
    }

    // Implements the logic behind the ChangePinStart instruction.
    //
    // The ChangePinStart instruction is handled here explicitly instead of relying on the generic instruction
    // handling mechanism. The reason is that a new wallet_certificate has to be constructed here, similar to the
    // registration functionality. Since both methods (registration and change_pin_start) mostly use the same
    // dependencies (which are different from the dependencies for handling instructions) they are kept together here.
    //
    // Changing the PIN is implemented by saving the current PIN in a separate location and replacing it by the new
    // PIN. From then on, the new PIN is used, although the pin change has to be committed first. A rollback is
    // verified against the previous PIN that is stored separately.
    pub async fn handle_change_pin_start_instruction<T, R, F, G, H, S>(
        &self,
        instruction: Instruction<ChangePinStart>,
        signing_keys: (&impl InstructionResultSigningKey, &impl WalletCertificateSigningKey),
        generators: &G,
        pin_policy: &impl PinPolicyEvaluator,
        user_state: &UserState<R, F, H, impl SecureEcdsaKey, S>,
    ) -> Result<InstructionResult<WalletCertificate>, InstructionError>
    where
        T: Committable,
        R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
        F: WalletFlags,
        G: Generator<Uuid> + Generator<DateTime<Utc>>,
        H: Hsm<Error = HsmError>
            + Decrypter<VerifyingKey, Error = HsmError>
            + Encrypter<VerifyingKey, Error = HsmError>,
    {
        if user_state.flags.solution_is_revoked() {
            return Err(InstructionError::WalletSolutionRevoked);
        }

        let (wallet_user, instruction_payload, _) = self
            .verify_and_extract_instruction(instruction, generators, pin_policy, user_state, |wallet_user| {
                wallet_user.encrypted_pin_pubkey.clone()
            })
            .await?;

        let pin_pubkey = instruction_payload.pin_pubkey.into_inner();

        if let Some(challenge) = wallet_user.instruction_challenge {
            pin_pubkey
                .verify(
                    challenge.bytes.as_slice(),
                    instruction_payload.pop_pin_pubkey.as_inner(),
                )
                .map_err(|_| InstructionError::Validation(InstructionValidationError::ChallengeMismatch))?;
        } else {
            return Err(InstructionError::Validation(
                InstructionValidationError::ChallengeMismatch,
            ));
        }

        let encrypted_pin_pubkey = Encrypter::encrypt(
            &user_state.wallet_user_hsm,
            &pin_pubkey_encryption_key_identifier(&self.keys.pin_pubkey_encryption_kids.current),
            pin_pubkey,
        )
        .await?;

        let tx = user_state.repositories.begin_transaction().await?;

        user_state
            .repositories
            .change_pin(
                &tx,
                &wallet_user.wallet_id,
                WithKid {
                    value: encrypted_pin_pubkey,
                    kid: self.keys.pin_pubkey_encryption_kids.current.clone(),
                },
                WalletUserState::Active,
            )
            .await?;

        let wallet_certificate = new_wallet_certificate(
            self.name.clone(),
            &self.keys.current_certificate_signing_key.kid,
            signing_keys.1,
            wallet_user.wallet_id,
            wallet_user.hw_pubkey,
            &pin_pubkey,
            self.wallet_certificate_validity,
            &user_state.wallet_user_hsm,
            generators,
        )
        .await?;

        let result = self
            .sign_instruction_result(signing_keys.0, wallet_certificate, generators)
            .await?;

        tx.commit().await?;

        Ok(result)
    }

    // RefreshWalletCertificate instruction
    //
    // Similar to ChangePinStart and Register. The new certificate has identical claims to the old one, except `iat`
    // and `exp` and (if applicable) `kid`. If the `pin_pubkey_encryption` kid is updated, the stored encrypted PIN
    // public key is also migrated.
    pub async fn handle_refresh_wallet_certificate_instruction<T, R, F, G, H, S>(
        &self,
        instruction: Instruction<RefreshWalletCertificate>,
        signing_keys: (&impl InstructionResultSigningKey, &impl WalletCertificateSigningKey),
        generators: &G,
        pin_policy: &impl PinPolicyEvaluator,
        user_state: &UserState<R, F, H, impl SecureEcdsaKey, S>,
    ) -> Result<InstructionResult<WalletCertificate>, InstructionError>
    where
        T: Committable,
        R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
        F: WalletFlags,
        G: Generator<Uuid> + Generator<DateTime<Utc>>,
        H: Hsm<Error = HsmError>
            + Decrypter<VerifyingKey, Error = HsmError>
            + Encrypter<VerifyingKey, Error = HsmError>,
    {
        if user_state.flags.solution_is_revoked() {
            return Err(InstructionError::WalletSolutionRevoked);
        }

        let (wallet_user, _, pin_pubkey) = self
            .verify_and_extract_instruction(instruction, generators, pin_policy, user_state, |wallet_user| {
                wallet_user.encrypted_pin_pubkey.clone()
            })
            .await?;

        // If the `pin_pubkey_encryption` kid is updated, also migrate the stored encrypted PIN public key.
        if wallet_user.encrypted_pin_pubkey.kid != self.keys.pin_pubkey_encryption_kids.current {
            let encrypted_pin_pubkey = Encrypter::encrypt(
                &user_state.wallet_user_hsm,
                &pin_pubkey_encryption_key_identifier(&self.keys.pin_pubkey_encryption_kids.current),
                pin_pubkey,
            )
            .await?;

            let tx = user_state.repositories.begin_transaction().await?;

            user_state
                .repositories
                .update_encrypted_pin_pubkey(
                    &tx,
                    &wallet_user.wallet_id,
                    WithKid {
                        value: encrypted_pin_pubkey,
                        kid: self.keys.pin_pubkey_encryption_kids.current.clone(),
                    },
                )
                .await?;

            tx.commit().await?;
        }

        let wallet_certificate = new_wallet_certificate(
            self.name.clone(),
            &self.keys.current_certificate_signing_key.kid,
            signing_keys.1,
            wallet_user.wallet_id,
            wallet_user.hw_pubkey,
            &pin_pubkey,
            self.wallet_certificate_validity,
            &user_state.wallet_user_hsm,
            generators,
        )
        .await?;

        self.sign_instruction_result(signing_keys.0, wallet_certificate, generators)
            .await
    }

    // Implements the logic behind the ChangePinRollback instruction.
    //
    // The ChangePinRollback instruction is handled here explicitly instead of relying on the generic instruction
    // handling mechanism. The reason is that the wallet_certificate included in the instruction has to be verified
    // against the temporarily saved previous pin public key of the wallet_user.
    pub async fn handle_change_pin_rollback_instruction<T, R, F, G, H, S>(
        &self,
        instruction: Instruction<ChangePinRollback>,
        instruction_result_signing_key: &impl InstructionResultSigningKey,
        generators: &G,
        pin_policy: &impl PinPolicyEvaluator,
        user_state: &UserState<R, F, H, impl SecureEcdsaKey, S>,
    ) -> Result<InstructionResult<()>, InstructionError>
    where
        T: Committable,
        R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
        F: WalletFlags,
        G: Generator<Uuid> + Generator<DateTime<Utc>>,
        H: Hsm<Error = HsmError> + Decrypter<VerifyingKey, Error = HsmError>,
    {
        if user_state.flags.solution_is_revoked() {
            return Err(InstructionError::WalletSolutionRevoked);
        }

        let (wallet_user, _, _) = self
            .verify_and_extract_instruction(instruction, generators, pin_policy, user_state, |wallet_user| {
                wallet_user
                    .encrypted_previous_pin_pubkey
                    .clone()
                    .unwrap_or(wallet_user.encrypted_pin_pubkey.clone())
            })
            .await?;

        debug!(
            "Starting database transaction and instruction handling process for user {}",
            &wallet_user.id
        );

        let tx = user_state.repositories.begin_transaction().await?;

        user_state
            .repositories
            .rollback_pin_change(&tx, &wallet_user.wallet_id)
            .await?;

        let result = self
            .sign_instruction_result(instruction_result_signing_key, (), generators)
            .await?;

        tx.commit().await?;

        Ok(result)
    }

    pub async fn handle_start_pin_recovery_instruction<T, R, F, G, H>(
        &self,
        instruction: Instruction<StartPinRecovery>,
        signing_keys: (&impl InstructionResultSigningKey, &impl WalletCertificateSigningKey),
        generators: &G,
        user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
    ) -> Result<InstructionResult<StartPinRecoveryResult>, InstructionError>
    where
        T: Committable,
        R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
        F: WalletFlags,
        G: Generator<Uuid> + Generator<DateTime<Utc>>,
        H: Hsm<Error = HsmError>
            + Decrypter<VerifyingKey, Error = HsmError>
            + Encrypter<VerifyingKey, Error = HsmError>,
    {
        if user_state.flags.solution_is_revoked() {
            return Err(InstructionError::WalletSolutionRevoked);
        }

        // This instruction is signed not by the user's current PIN, as they are
        // recovering from having forgotten it. Instead it is signed by a newly chosen
        // PIN. To verify the instruction against that PIN key, we therefore first have
        // to extract it from the instruction itself.
        let pin_pubkey = instruction
            .instruction
            .dangerous_parse_unverified() // `verify_pin_and_extract_instruction()` below verifies this properly.
            .map_err(InstructionValidationError::VerificationFailed)?
            .payload
            .pin_pubkey
            .into_inner();

        let encrypted_pin_pubkey = Encrypter::encrypt(
            &user_state.wallet_user_hsm,
            &pin_pubkey_encryption_key_identifier(&self.keys.pin_pubkey_encryption_kids.current),
            pin_pubkey,
        )
        .await?;

        let (wallet_user, instruction_payload, _) = self
            .verify_and_extract_instruction(instruction, generators, &PinRecoveryPinPolicy, user_state, |_| {
                WithKid {
                    value: encrypted_pin_pubkey.clone(),
                    kid: self.keys.pin_pubkey_encryption_kids.current.clone(),
                }
            })
            .await?;

        // Handle the issuance part without persisting the generated keys
        let (issuance_result, keys) =
            perform_issuance(instruction_payload.issuance_instruction, user_state, generators).await?;

        let tx = user_state.repositories.begin_transaction().await?;

        user_state
            .repositories
            .change_pin(
                &tx,
                &wallet_user.wallet_id,
                WithKid {
                    value: encrypted_pin_pubkey,
                    kid: self.keys.pin_pubkey_encryption_kids.current.clone(),
                },
                WalletUserState::RecoveringPin,
            )
            .await?;

        user_state
            .repositories
            .save_keys(
                &tx,
                WalletUserKeys {
                    wallet_user_id: wallet_user.id,
                    batch_id: generators.generate(),
                    keys: keys
                        .iter()
                        .map(|key| WalletUserKey {
                            wallet_user_key_id: generators.generate(),
                            key: WithKid {
                                value: key.clone(),
                                kid: user_state.attestation_wrapping_kids.current.clone(),
                            },
                            is_blocked: true,
                        })
                        .collect(),
                },
            )
            .await?;

        // Clear the unsuccesful PIN entries, so that even if the user was in timeout before they started
        // PIN recovery, they can send the `DiscloseRecoveryCodePinRecovery` after this.
        // This cannot be abused by a malicious user to disable the timeout mechanism, because after this,
        // this wallet account is committed to PIN recovery and PIN recovery will need to be completed
        // before the user can do anything else.
        user_state
            .repositories
            .reset_unsuccessful_pin_entries(&tx, &wallet_user.wallet_id)
            .await?;

        let (instruction_result_signing_key, certificate_signing_key) = signing_keys;

        let certificate = new_wallet_certificate(
            self.name.clone(),
            &self.keys.current_certificate_signing_key.kid,
            certificate_signing_key,
            wallet_user.wallet_id,
            wallet_user.hw_pubkey,
            &pin_pubkey,
            self.wallet_certificate_validity,
            &user_state.wallet_user_hsm,
            generators,
        )
        .await?;

        let result = self
            .sign_instruction_result(
                instruction_result_signing_key,
                StartPinRecoveryResult {
                    issuance_result,
                    certificate,
                },
                generators,
            )
            .await?;

        tx.commit().await?;

        Ok(result)
    }

    async fn verify_and_extract_instruction<T, R, F, I, G, H, P, S>(
        &self,
        instruction: Instruction<I>,
        generators: &G,
        pin_policy: &impl PinPolicyEvaluator,
        user_state: &UserState<R, F, H, impl SecureEcdsaKey, S>,
        pin_pubkey: P,
    ) -> Result<(WalletUser, I, VerifyingKey), InstructionError>
    where
        T: Committable,
        R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
        F: WalletFlags,
        I: InstructionAndResult + ValidateInstruction + PinChecks,
        G: Generator<Uuid> + Generator<DateTime<Utc>>,
        H: Hsm<Error = HsmError> + Decrypter<VerifyingKey, Error = HsmError>,
        P: Fn(&WalletUser) -> WithKid<Encrypted<VerifyingKey>>,
    {
        debug!("Verifying certificate and retrieving wallet user");

        let (wallet_user, pin_pubkey) = verify_wallet_certificate(
            &instruction.certificate,
            &CertificateSigningKeysByKid::new(&self.keys, generators),
            &self.keys.pin_pubkey_encryption_kids,
            I::pin_checks_options(),
            pin_pubkey,
            user_state,
        )
        .await?;

        let (instruction, pin_pubkey) = self
            .verify_pin_and_extract_instruction(
                &wallet_user,
                instruction,
                generators,
                pin_pubkey,
                pin_policy,
                user_state,
            )
            .await?;

        Ok((wallet_user, instruction, pin_pubkey))
    }

    /// Verify the provided user's PIN and the provided instruction.
    ///
    /// The `pin_pubkey` is used if provided; if not, the PIN public key from the `wallet_user` is used.
    async fn verify_pin_and_extract_instruction<T, R, F, I, G, H, S>(
        &self,
        wallet_user: &WalletUser,
        instruction: Instruction<I>,
        generators: &G,
        pin_pubkey: WithKid<Encrypted<VerifyingKey>>,
        pin_policy: &impl PinPolicyEvaluator,
        user_state: &UserState<R, F, H, impl SecureEcdsaKey, S>,
    ) -> Result<(I, VerifyingKey), InstructionError>
    where
        T: Committable,
        R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
        F: WalletFlags,
        I: InstructionAndResult + ValidateInstruction,
        G: Generator<Uuid> + Generator<DateTime<Utc>>,
        H: Hsm<Error = HsmError> + Decrypter<VerifyingKey, Error = HsmError>,
    {
        debug!(
            "Starting database transaction and instruction handling process for user {}",
            &wallet_user.id
        );

        let tx = user_state.repositories.begin_transaction().await?;

        debug!("Clearing instruction challenge");

        user_state
            .repositories
            .clear_instruction_challenge(&tx, &wallet_user.wallet_id)
            .await?;

        // Commit the transaction on error anyway, because we want to persist the `clear_instruction_challenge`.
        let (tx, result) = commit_on_error::<_, _, _, InstructionError>(tx, async |tx: &T| {
            debug!("Evaluating pin policy state");

            let pin_eval = pin_policy.evaluate(
                wallet_user.unsuccessful_pin_entries + 1,
                wallet_user.last_unsuccessful_pin_entry,
                generators.generate(),
            );

            // An evaluation result of blocked permanently can only occur once. This fact is stored in the database
            // for the wallet_user. Subsequent calls will verify if the user is blocked against the database.
            if matches!(pin_eval, PinPolicyEvaluation::InTimeout { timeout: _ }) {
                return Err(pin_eval.into());
            }

            debug!("Verifying instruction");

            let verification_result = self
                .verify_instruction(
                    &instruction,
                    wallet_user,
                    pin_pubkey,
                    generators,
                    &user_state.wallet_user_hsm,
                )
                .await;

            match verification_result {
                Ok((challenge_response_payload, assertion_counter, pin_pubkey)) => {
                    debug!("Instruction successfully verified, validating instruction");

                    challenge_response_payload.payload.validate_instruction(wallet_user)?;

                    debug!("Instruction successfully validated, resetting pin retries");

                    let reset_pin_entries = user_state
                        .repositories
                        .reset_unsuccessful_pin_entries(tx, &wallet_user.wallet_id);

                    let instruction_counters = Self::update_instruction_counters(
                        tx,
                        wallet_user,
                        &user_state.repositories,
                        challenge_response_payload.sequence_number,
                        assertion_counter,
                    );

                    try_join!(reset_pin_entries, instruction_counters)?;

                    Ok((challenge_response_payload.payload, pin_pubkey))
                }
                Err(validation_error) => {
                    if matches!(validation_error, InstructionValidationError::VerificationFailed(_)) {
                        debug!("Instruction validation failed, registering unsuccessful pin entry");

                        user_state
                            .repositories
                            .register_unsuccessful_pin_entry(
                                tx,
                                &wallet_user.wallet_id,
                                matches!(pin_eval, PinPolicyEvaluation::BlockedPermanently),
                                generators.generate(),
                            )
                            .await?;
                        Err(pin_eval.into())
                    } else {
                        Err(InstructionError::Validation(validation_error))
                    }
                }
            }
        })
        .await?;

        tx.commit().await?;

        Ok(result)
    }

    async fn update_instruction_counters<T, R>(
        tx: &T,
        wallet_user: &WalletUser,
        repositories: &R,
        instruction_sequence_number: u64,
        assertion_counter: Option<AssertionCounter>,
    ) -> Result<(), PersistenceError>
    where
        T: Committable,
        R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
    {
        debug!(
            "Updating instruction sequence number to {}",
            instruction_sequence_number
        );

        let update_sequence_number =
            repositories.update_instruction_sequence_number(tx, &wallet_user.wallet_id, instruction_sequence_number);

        if let Some(assertion_counter) = assertion_counter {
            let update_assertion_counter =
                repositories.update_apple_assertion_counter(tx, &wallet_user.wallet_id, assertion_counter);
            try_join!(update_sequence_number, update_assertion_counter)?;
        } else {
            try_join!(update_sequence_number)?;
        }

        Ok(())
    }

    fn verify_registration_challenge(
        certificate_signing_pubkeys: &CertificateSigningKeysByKid,
        challenge: &[u8],
    ) -> Result<RegistrationChallengeClaims, RegistrationError> {
        let jwt: UnverifiedJwt<RegistrationChallengeClaims, HeaderWithKid> = String::from_utf8(challenge.to_owned())
            .map_err(RegistrationError::ChallengeDecoding)?
            .parse()
            .map_err(RegistrationError::ChallengeParsing)?;
        jwt.parse_and_verify_with_sub_by_kid(certificate_signing_pubkeys)
            .map_err(RegistrationError::ChallengeValidation)
            .map(|(_, claims)| claims)
    }

    fn verify_instruction_challenge<'a>(
        wallet_user: &'a WalletUser,
        time_generator: &impl Generator<DateTime<Utc>>,
    ) -> Result<&'a InstructionChallenge, InstructionValidationError> {
        let challenge = wallet_user
            .instruction_challenge
            .as_ref()
            .ok_or(InstructionValidationError::ChallengeMismatch)?;

        if challenge.expiration_date_time < time_generator.generate() {
            return Err(InstructionValidationError::ChallengeTimeout);
        }

        Ok(challenge)
    }

    /// Verify the provided instruction for the specified user.
    ///
    /// The `pin_pubkey` is used if provided; if not, the PIN public key from the `wallet_user` is used.
    async fn verify_instruction<I, D>(
        &self,
        instruction: &Instruction<I>,
        wallet_user: &WalletUser,
        pin_pubkey: WithKid<Encrypted<VerifyingKey>>,
        time_generator: &impl Generator<DateTime<Utc>>,
        verifying_key_decrypter: &D,
    ) -> Result<(ChallengeResponsePayload<I>, Option<AssertionCounter>, VerifyingKey), InstructionValidationError>
    where
        I: InstructionAndResult,
        D: Decrypter<VerifyingKey, Error = HsmError>,
    {
        let challenge = Self::verify_instruction_challenge(wallet_user, time_generator)?;

        self.keys.pin_pubkey_encryption_kids.validate(&pin_pubkey.kid)?;

        let pin_pubkey = verifying_key_decrypter
            .decrypt(&pin_pubkey_encryption_key_identifier(&pin_pubkey.kid), pin_pubkey.value)
            .await?;

        let sequence_number_comparison = SequenceNumberComparison::LargerThan(wallet_user.instruction_sequence_number);
        let (parsed, assertion_counter) = match wallet_user.attestation {
            WalletUserAttestation::Apple { assertion_counter } => instruction
                .instruction
                .parse_and_verify_apple(
                    &challenge.bytes,
                    sequence_number_comparison,
                    &wallet_user.hw_pubkey,
                    &self.apple_config.app_identifier,
                    assertion_counter,
                    &pin_pubkey,
                )
                .map(|(parsed, assertion_counter)| (parsed, Some(assertion_counter))),
            // TODO (PVW-5293): Block a device if its attestations match an entry in the deny list.
            WalletUserAttestation::Android { .. } => instruction
                .instruction
                .parse_and_verify_google(
                    &challenge.bytes,
                    sequence_number_comparison,
                    &wallet_user.hw_pubkey,
                    &pin_pubkey,
                )
                .map(|parsed| (parsed, None)),
        }
        .map_err(InstructionValidationError::VerificationFailed)?;

        Ok((parsed, assertion_counter, pin_pubkey))
    }

    /// Verify the provided hardware signed instruction for the specified user.
    fn verify_hw_signed_instruction<I>(
        &self,
        instruction: &HwSignedInstruction<I>,
        wallet_user: &WalletUser,
        time_generator: &impl Generator<DateTime<Utc>>,
    ) -> Result<(ChallengeResponsePayload<I>, Option<AssertionCounter>), InstructionValidationError>
    where
        I: InstructionAndResult,
    {
        let challenge = Self::verify_instruction_challenge(wallet_user, time_generator)?;

        let sequence_number_comparison = SequenceNumberComparison::LargerThan(wallet_user.instruction_sequence_number);
        let (parsed, assertion_counter) = match wallet_user.attestation {
            WalletUserAttestation::Apple { assertion_counter } => instruction
                .instruction
                .parse_and_verify_apple(
                    &challenge.bytes,
                    sequence_number_comparison,
                    &wallet_user.hw_pubkey,
                    &self.apple_config.app_identifier,
                    assertion_counter,
                )
                .map(|(parsed, assertion_counter)| (parsed, Some(assertion_counter))),
            // TODO (PVW-5293): Block a device if its attestations match an entry in the deny list.
            WalletUserAttestation::Android { .. } => instruction
                .instruction
                .parse_and_verify_google(&challenge.bytes, sequence_number_comparison, &wallet_user.hw_pubkey)
                .map(|parsed| (parsed, None)),
        }
        .map_err(InstructionValidationError::VerificationFailed)?;

        Ok((parsed, assertion_counter))
    }

    async fn sign_instruction_result<R>(
        &self,
        instruction_result_signing_key: &impl InstructionResultSigningKey,
        result: R,
        time: &impl Generator<DateTime<Utc>>,
    ) -> Result<InstructionResult<R>, InstructionError>
    where
        R: Serialize + DeserializeOwned,
    {
        let claims = InstructionResultClaims {
            result,
            iss: self.name.to_string(),
            iat: time.generate(),
        };

        SignedJwt::sign_with_sub_and_kid(claims, instruction_result_signing_key)
            .await
            .map(Into::into)
            .map_err(InstructionError::Signing)
    }
}

#[cfg(any(test, feature = "mock_play_integrity"))]
pub mod mock_play_integrity {
    use std::collections::HashSet;

    use android_attest::play_integrity::integrity_verdict::IntegrityVerdict;

    use super::IntegrityTokenDecoder;

    #[derive(Debug, thiserror::Error)]
    #[error("mock play integrity client error to be used in tests")]
    pub struct MockPlayIntegrityClientError {}

    pub struct MockPlayIntegrityClient {
        pub package_name: String,
        pub certificate_hashes: HashSet<Vec<u8>>,
        pub has_error: bool,
    }

    impl MockPlayIntegrityClient {
        pub fn new(package_name: String, certificate_hashes: HashSet<Vec<u8>>) -> Self {
            Self {
                package_name,
                certificate_hashes,
                has_error: false,
            }
        }
    }

    impl IntegrityTokenDecoder for MockPlayIntegrityClient {
        type Error = MockPlayIntegrityClientError;

        async fn decode_token(&self, integrity_token: &str) -> Result<(IntegrityVerdict, String), Self::Error> {
            if self.has_error {
                return Err(MockPlayIntegrityClientError {});
            }

            // For testing, assume that the mock integrity token simply equals the request hash.
            let verdict = IntegrityVerdict::new_mock(
                self.package_name.clone(),
                integrity_token.to_string(),
                self.certificate_hashes.clone(),
            );
            let json = serde_json::to_string(&verdict).unwrap();

            Ok((verdict, json))
        }
    }
}

#[cfg(any(test, feature = "test"))]
pub mod mock {
    use std::collections::HashSet;
    use std::sync::LazyLock;

    use android_attest::mock_chain::MockCaChain;
    use apple_app_attest::MockAttestationCa;
    use attestation_types::claim_path::SdJwtClaimsPathPointer;
    use attestation_types::pid_constants::PID_ATTESTATION_TYPE;
    use attestation_types::pid_constants::PID_RECOVERY_CODE;
    use crypto::keys::PublicKey;
    use crypto::kid::Kid;
    use crypto::server_keys::generate::Ca;
    use hsm::model::test::MockHsm;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::Generate;
    use platform_support::attested_key::mock::MockAppleAttestedKey;
    use sd_jwt::builder::SignedSdJwt;
    use sd_jwt::sd_jwt::UnverifiedSdJwt;
    use sd_jwt::test::disclose_claims;
    use token_status_list::status_list_service::mock::MockStatusListService;
    use token_status_list::status_list_service::mock::generate_status_claims;
    use utils::vec_nonempty;
    use wallet_provider_persistence::repositories::mock::WalletUserTestRepo;

    use super::mock_play_integrity::MockPlayIntegrityClient;
    use super::*;
    use crate::flags::mock::StubWalletFlags;
    use crate::wallet_certificate;
    use crate::wia_issuer::mock::MockWiaIssuer;

    pub static MOCK_APPLE_CA: LazyLock<MockAttestationCa> = LazyLock::new(MockAttestationCa::generate);
    pub static MOCK_GOOGLE_CA_CHAIN: LazyLock<MockCaChain> = LazyLock::new(|| MockCaChain::generate(1));

    pub static MOCK_WPTL_CA: LazyLock<Ca> = LazyLock::new(|| Ca::generate_wptl_mock_ca().unwrap());

    pub static RECOVERY_CODE_CONFIG: LazyLock<RecoveryCodeConfig> = LazyLock::new(|| {
        RecoveryCodeConfig(
            [(
                PID_ATTESTATION_TYPE.to_string(),
                vec_nonempty![ClaimPath::SelectByKey(PID_RECOVERY_CODE.to_string())],
            )]
            .into(),
        )
    });

    pub type MockAccountServer = AccountServer<RevocationStatusList, MockPlayIntegrityClient>;

    #[derive(Clone, Copy)]
    pub enum AttestationType {
        Apple,
        Google,
    }

    #[derive(Clone, Copy)]
    pub enum AttestationCa<'a> {
        Apple(&'a MockAttestationCa),
        Google(&'a MockCaChain),
    }

    impl GoogleCrlProvider for RevocationStatusList {
        async fn get_crl(&self) -> Result<RevocationStatusList, android_crl::Error> {
            Ok(self.clone())
        }
    }

    pub fn mock_status_list_service() -> MockStatusListService {
        let mut status_list_service = MockStatusListService::new();
        status_list_service
            .expect_obtain_status_claims()
            .returning(|_, _, copies| {
                let uri = "https://example.com/wia".parse().unwrap();
                Ok(generate_status_claims(&uri, copies))
            });
        status_list_service
    }

    pub fn setup_account_server(
        certificate_signing_pubkey: &VerifyingKey,
        certificate_signing_kid: Kid,
        crl: RevocationStatusList,
    ) -> MockAccountServer {
        let integrity_client = MockPlayIntegrityClient::new(
            "com.example.app".to_string(),
            HashSet::from([crypto::utils::random_bytes(16)]),
        );

        AccountServer::new(
            "mock_account_server".into(),
            Duration::from_millis(15000),
            Duration::from_secs(3600),
            AccountServerKeys {
                current_certificate_signing_key: CurrentCertificateSigningKey {
                    kid: certificate_signing_kid,
                    public_key: PublicKey::from(*certificate_signing_pubkey),
                },
                previous_certificate_signing_keys: HashMap::new(),
                pin_pubkey_encryption_kids: KidPair {
                    current: wallet_certificate::mock::ENCRYPTION_KID.clone(),
                    previous: None,
                },
                revocation_code_kids: KidPair {
                    current: wallet_certificate::mock::REVOCATION_CODE_ENCRYPTION_KID.clone(),
                    previous: None,
                },
            },
            RECOVERY_CODE_CONFIG.clone(),
            AppleAttestationConfiguration {
                app_identifier: AppIdentifier::new_mock(),
                environment: AttestationEnvironment::Development,
                trust_anchors: vec![MOCK_APPLE_CA.trust_anchor().to_owned()],
            },
            AndroidAttestationConfiguration {
                root_public_keys: vec![RootPublicKey::Rsa(MOCK_GOOGLE_CA_CHAIN.root_public_key.clone())],
                package_name: integrity_client.package_name.clone(),
                certificate_hashes: integrity_client.certificate_hashes.clone(),
                installation_method: InstallationMethod::default(),
            },
            crl,
            integrity_client,
        )
    }

    pub type MockUserState =
        UserState<WalletUserTestRepo, StubWalletFlags, MockHsm<HsmError>, SigningKey, MockStatusListService>;

    pub fn user_state<R, S>(
        repositories: R,
        flags: StubWalletFlags,
        wallet_user_hsm: MockHsm<HsmError>,
        wrapping_kid: Kid,
        pid_issuer_trust_anchors: TrustAnchors,
        wia_status_list: S,
    ) -> UserState<R, StubWalletFlags, MockHsm<HsmError>, SigningKey, S> {
        let key_attestation_key_pair = MOCK_WPTL_CA.generate_key_attestation_mock().unwrap();
        let key_storage_tsl_key_pair = MOCK_WPTL_CA.generate_key_storage_status_list_mock().unwrap();

        UserState {
            repositories,
            flags: flags.clone(),
            wallet_user_hsm,
            wia_issuer: MockWiaIssuer::new_mock(&MOCK_WPTL_CA),
            wia_status_tracking_validity: Duration::from_hours(24),
            key_attestation_key_pair,
            key_attestation_certification: "https://wallet-provider.example.com/certification".parse().unwrap(),
            key_storage_status_tracking_validity: Duration::from_hours(24),
            attestation_wrapping_kids: KidPair {
                current: wrapping_kid,
                previous: None,
            },
            pid_issuer_trust_anchors,
            wia_status_list,
            key_storage_status_list: KeyStorageStatusList::try_new(
                "https://wallet-provider.example.com/certification".parse().unwrap(),
                Duration::from_hours(1),
                Duration::from_mins(5),
                key_storage_tsl_key_pair,
                flags,
            )
            .unwrap(),
        }
    }

    #[derive(Debug)]
    pub enum MockHardwareKey {
        Apple(MockAppleAttestedKey),
        Google(SigningKey),
    }

    impl MockHardwareKey {
        pub fn verifying_key(&self) -> &VerifyingKey {
            match self {
                Self::Apple(attested_key) => attested_key.verifying_key(),
                Self::Google(signing_key) => signing_key.verifying_key(),
            }
        }

        pub async fn sign_instruction_challenge<I>(
            &self,
            wallet_id: WalletId,
            instruction_sequence_number: u64,
            certificate: WalletCertificate,
        ) -> InstructionChallengeRequest
        where
            I: InstructionAndResult,
        {
            match self {
                Self::Apple(attested_key) => {
                    InstructionChallengeRequest::new_apple::<I>(
                        wallet_id.into(),
                        instruction_sequence_number,
                        attested_key,
                        certificate,
                    )
                    .await
                }
                Self::Google(signing_key) => {
                    InstructionChallengeRequest::new_google::<I>(
                        wallet_id.into(),
                        instruction_sequence_number,
                        signing_key,
                        certificate,
                    )
                    .await
                }
            }
            .unwrap()
        }

        pub async fn sign_instruction<T>(
            &self,
            instruction: T,
            challenge: Vec<u8>,
            instruction_sequence_number: u64,
            pin_privkey: &SigningKey,
            certificate: WalletCertificate,
        ) -> Instruction<T>
        where
            T: Serialize + DeserializeOwned,
        {
            match self {
                Self::Apple(attested_key) => {
                    Instruction::new_apple(
                        instruction,
                        challenge,
                        instruction_sequence_number,
                        attested_key,
                        pin_privkey,
                        certificate,
                    )
                    .await
                }
                Self::Google(signing_key) => {
                    Instruction::new_google(
                        instruction,
                        challenge,
                        instruction_sequence_number,
                        signing_key,
                        pin_privkey,
                        certificate,
                    )
                    .await
                }
            }
            .unwrap()
        }

        pub async fn sign_hw_signed_instruction<T>(
            &self,
            instruction: T,
            challenge: Vec<u8>,
            instruction_sequence_number: u64,
            certificate: WalletCertificate,
        ) -> HwSignedInstruction<T>
        where
            T: Serialize + DeserializeOwned,
        {
            match self {
                Self::Apple(attested_key) => {
                    HwSignedInstruction::new_apple(
                        instruction,
                        challenge,
                        instruction_sequence_number,
                        attested_key,
                        certificate,
                    )
                    .await
                }
                Self::Google(signing_key) => {
                    HwSignedInstruction::new_google(
                        instruction,
                        challenge,
                        instruction_sequence_number,
                        signing_key,
                        certificate,
                    )
                    .await
                }
            }
            .unwrap()
        }
    }

    pub fn recovery_code_sd_jwt(issuer_ca: &Ca) -> (SigningKey, UnverifiedSdJwt) {
        let issuer_key = issuer_ca.generate_issuer_mock().unwrap();
        let holder_key = SigningKey::generate();
        let sd_jwt =
            SignedSdJwt::pid_example(&issuer_key, &PublicKeyRef::from(holder_key.verifying_key())).into_verified();

        let sd_jwt = disclose_claims(sd_jwt, [&SdJwtClaimsPathPointer::from_keys(&[PID_RECOVERY_CODE])]).into();
        (holder_key, sd_jwt)
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::collections::HashMap;
    use std::num::NonZeroU8;
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::time::Duration;

    use android_attest::attestation_extension::key_description::KeyDescription;
    use android_attest::mock_chain::MockCaChain;
    use apple_app_attest::AssertionCounter;
    use apple_app_attest::AssertionError;
    use apple_app_attest::AssertionValidationError;
    use apple_app_attest::MockAttestationCa;
    use attestation_types::claim_path::ClaimPath;
    use attestation_types::pid_constants::PID_ATTESTATION_TYPE;
    use attestation_types::pid_constants::PID_BSN;
    use attestation_types::pid_constants::PID_RECOVERY_CODE;
    use base64::prelude::*;
    use chrono::DateTime;
    use chrono::TimeZone;
    use chrono::Utc;
    use crypto::keys::EcdsaKey;
    use crypto::keys::PublicKey;
    use crypto::keys::PublicKeyRef;
    use crypto::kid::Kid;
    use crypto::server_keys::generate::Ca;
    use crypto::trust_anchor::TrustAnchors;
    use crypto::utils::random_bytes;
    use futures::FutureExt;
    use hsm::model::Hsm;
    use hsm::model::encrypted::Encrypted;
    use hsm::model::encrypted::SivEncrypted;
    use hsm::model::encrypter::Encrypter;
    use hsm::model::test::MockHsm;
    use hsm::service::HsmError;
    use jwt::KeyWithKid;
    use jwt::nonce::Nonce;
    use p256::ecdsa::SigningKey;
    use p256::ecdsa::VerifyingKey;
    use p256::elliptic_curve::Generate;
    use platform_support::attested_key::mock::MockAppleAttestedKey;
    use rstest::rstest;
    use sd_jwt::sd_jwt::VerifiedSdJwt;
    use semver::Version;
    use token_status_list::status_list_service::mock::MockStatusListService;
    use utils::generator::UuidV4AndTimeGenerator;
    use utils::generator::mock::MockTimeGenerator;
    use utils::vec_nonempty;
    use uuid::Uuid;
    use uuid::uuid;
    use wallet_account::ACCEPTED_SD_JWT_ISSUER_ALGORITHMS;
    use wallet_account::RevocationCode;
    use wallet_account::messages::errors::AccountRevokedData;
    use wallet_account::messages::errors::IncorrectPinData;
    use wallet_account::messages::errors::RevocationReason;
    use wallet_account::messages::instructions::ChangePinCommit;
    use wallet_account::messages::instructions::ChangePinRollback;
    use wallet_account::messages::instructions::ChangePinStart;
    use wallet_account::messages::instructions::CheckPin;
    use wallet_account::messages::instructions::InstructionAndResult;
    use wallet_account::messages::instructions::InstructionResult;
    use wallet_account::messages::instructions::IssuanceKeySetRequest;
    use wallet_account::messages::instructions::IssueWia;
    use wallet_account::messages::instructions::PairTransfer;
    use wallet_account::messages::instructions::PerformIssuance;
    use wallet_account::messages::instructions::ResetTransfer;
    use wallet_account::messages::instructions::Sign;
    use wallet_account::messages::instructions::StartPinRecovery;
    use wallet_account::messages::registration::WalletCertificate;
    use wallet_account::signed::ChallengeResponse;
    use wallet_provider_domain::keys::KidPair;
    use wallet_provider_domain::model::FailingPinPolicy;
    use wallet_provider_domain::model::QueryResult;
    use wallet_provider_domain::model::TimeoutPinPolicy;
    use wallet_provider_domain::model::wallet_user::InstructionChallenge;
    use wallet_provider_domain::model::wallet_user::RevocationRegistration;
    use wallet_provider_domain::model::wallet_user::WalletUserState;
    use wallet_provider_domain::model::wallet_user::WithKid;
    use wallet_provider_domain::repository::Committable;
    use wallet_provider_domain::repository::MockTransaction;
    use wallet_provider_domain::repository::TransactionStarter;
    use wallet_provider_domain::repository::WalletUserRepository;
    use wallet_provider_persistence::repositories::mock::MockTransactionalWalletUserRepository;
    use wallet_provider_persistence::repositories::mock::WalletUserTestRepo;

    use super::AndroidAppAttestationError;
    use super::ChallengeError;
    use super::InstructionError;
    use super::InstructionValidationError;
    use super::RegistrationError;
    use super::UserState;
    use super::mock;
    use super::mock::AttestationCa;
    use super::mock::AttestationType;
    use super::mock::MOCK_APPLE_CA;
    use super::mock::MOCK_GOOGLE_CA_CHAIN;
    use super::mock::MockAccountServer;
    use super::mock::MockHardwareKey;
    use super::mock::MockUserState;
    use super::mock::RECOVERY_CODE_CONFIG;
    use super::mock::mock_status_list_service;
    use super::mock::recovery_code_sd_jwt;
    use super::mock_play_integrity::MockPlayIntegrityClient;
    use crate::account_server::RecoveryCodeConfig;
    use crate::account_server::WalletCertificateError;
    use crate::account_server::mock::user_state;
    use crate::flags::WalletFlags;
    use crate::flags::mock::StubWalletFlags;
    use crate::instructions::PinCheckOptions;
    use crate::keys::WalletCertificateSigningKey;
    use crate::keys::pin_pubkey_encryption_key_identifier;
    use crate::keys::revocation_code_key_identifiers;
    use crate::wallet_certificate;
    use crate::wallet_certificate::mock::WalletCertificateSetup;
    use crate::wallet_certificate::mock::setup_hsm;
    use crate::wallet_certificate::verify_wallet_certificate;

    fn verified_recovery_code_sd_jwt() -> VerifiedSdJwt {
        let issuer_ca = Ca::generate_issuer_mock_ca().unwrap();
        recovery_code_sd_jwt(&issuer_ca)
            .1
            .into_verified_against_trust_anchors(
                &issuer_ca.to_trust_anchors(),
                ACCEPTED_SD_JWT_ISSUER_ALGORITHMS,
                &MockTimeGenerator::default(),
            )
            .unwrap()
    }

    #[test]
    fn extract_recovery_code() {
        let result = RECOVERY_CODE_CONFIG.extract_from_sd_jwt(&verified_recovery_code_sd_jwt());
        assert!(result.is_ok());
        assert_eq!(
            result.unwrap().as_ref(),
            "cff292503cba8c4fbf2e5820dcdc468ae00f40c87b1af35513375800128fc00d"
        );
    }

    #[test]
    fn extract_recovery_code_incorrect_path() {
        let config = RecoveryCodeConfig(
            [(
                PID_ATTESTATION_TYPE.to_string(),
                vec_nonempty![ClaimPath::SelectByKey(PID_BSN.to_string())],
            )]
            .into(),
        );

        let result = config.extract_from_sd_jwt(&verified_recovery_code_sd_jwt());
        assert!(result.is_err());
        assert_matches!(result.unwrap_err(), InstructionError::MissingRecoveryCode);
    }

    #[test]
    fn extract_recovery_code_unknown_attestation_type() {
        let attestation_type = "urn:example:pid:nl:0".to_string();
        let config = RecoveryCodeConfig(
            [(
                attestation_type,
                vec_nonempty![ClaimPath::SelectByKey(PID_RECOVERY_CODE.to_string())],
            )]
            .into(),
        );

        let result = config.extract_from_sd_jwt(&verified_recovery_code_sd_jwt());
        assert!(result.is_err());
        assert_matches!(result.unwrap_err(), InstructionError::UnknownPidAttestationType(r#type) if r#type == PID_ATTESTATION_TYPE);
    }

    async fn do_registration(
        account_server: &MockAccountServer,
        certificate_signing_key: &impl WalletCertificateSigningKey,
        pin_privkey: &SigningKey,
        attestation_ca: AttestationCa<'_>,
        wrapping_kid: Kid,
    ) -> Result<
        (
            WalletCertificate,
            RevocationCode,
            WithKid<SivEncrypted<RevocationCode>>,
            MockHardwareKey,
            MockHsm<HsmError>,
        ),
        RegistrationError,
    > {
        let encrypted_revocation_code = Arc::new(Mutex::new(None));
        let repo_encrypted_revocation_code = Arc::clone(&encrypted_revocation_code);
        let mut wallet_user_repo = MockTransactionalWalletUserRepository::new();
        wallet_user_repo
            .expect_begin_transaction()
            .returning(|| Ok(MockTransaction));
        wallet_user_repo
            .expect_create_wallet_user()
            .returning(move |_, wallet_user_create| {
                repo_encrypted_revocation_code
                    .lock()
                    .unwrap()
                    .replace(wallet_user_create.encrypted_revocation_code);

                Ok(uuid!("d944f36e-ffbd-402f-b6f3-418cf4c49e08"))
            });

        let hsm = setup_hsm().await;
        let user_state = user_state(
            wallet_user_repo,
            StubWalletFlags::default(),
            hsm,
            wrapping_kid,
            // Not needed in these tests.
            TrustAnchors::empty(),
            MockStatusListService::default(),
        );

        let challenge = account_server
            .registration_challenge(certificate_signing_key, &user_state, &MockTimeGenerator::default())
            .await
            .expect("Could not get registration challenge");

        let challenge_hash = crypto::utils::sha256_into_vec(&challenge);
        let (registration_message, hw_privkey) = match attestation_ca {
            AttestationCa::Apple(apple_mock_ca) => {
                let (attested_key, attestation_data) = MockAppleAttestedKey::new_with_attestation(
                    apple_mock_ca,
                    &challenge_hash,
                    account_server.apple_config.environment,
                    account_server.apple_config.app_identifier.clone(),
                );
                let registration_message =
                    ChallengeResponse::new_apple(&attested_key, attestation_data, pin_privkey, challenge)
                        .await
                        .expect("Could not sign new Apple attested registration");

                (registration_message, MockHardwareKey::Apple(attested_key))
            }
            AttestationCa::Google(android_mock_ca_chain) => {
                let integrity_token = BASE64_STANDARD.encode(&challenge_hash);
                let key_description = KeyDescription::new_valid_mock(challenge_hash);

                let (attested_certificate_chain, attested_private_key) =
                    android_mock_ca_chain.generate_attested_leaf_certificate(&key_description);
                let registration_message = ChallengeResponse::new_google(
                    &attested_private_key,
                    attested_certificate_chain.try_into().unwrap(),
                    integrity_token,
                    pin_privkey,
                    challenge,
                )
                .await
                .expect("Could not sign new Google attested registration");

                (registration_message, MockHardwareKey::Google(attested_private_key))
            }
        };

        account_server
            .register(
                certificate_signing_key,
                registration_message,
                &user_state,
                &MockTimeGenerator::default(),
            )
            .await
            .map(|(wallet_certificate, revocation_code)| {
                let UserState {
                    wallet_user_hsm,
                    repositories,
                    ..
                } = user_state;

                // Extract the encrypted revocation code as stored in the mock database.
                std::mem::drop(repositories);
                let encrypted_revocation_code = Arc::into_inner(encrypted_revocation_code)
                    .unwrap()
                    .into_inner()
                    .unwrap()
                    .unwrap();

                (
                    wallet_certificate,
                    revocation_code,
                    encrypted_revocation_code,
                    hw_privkey,
                    wallet_user_hsm,
                )
            })
    }

    async fn setup_and_do_registration(
        attestation_type: AttestationType,
    ) -> (
        WalletCertificateSetup,
        MockAccountServer,
        MockHardwareKey,
        WalletCertificate,
        RevocationCode,
        MockUserState,
    ) {
        let wrapping_kid = Kid::try_from("0").unwrap();

        let setup = WalletCertificateSetup::new().await;
        let account_server = mock::setup_account_server(
            &setup.signing_pubkey,
            Kid::try_from(setup.pin_privkey.kid()).unwrap(),
            Default::default(),
        );

        let attestation_ca = match attestation_type {
            AttestationType::Apple => AttestationCa::Apple(&MOCK_APPLE_CA),
            AttestationType::Google => AttestationCa::Google(&MOCK_GOOGLE_CA_CHAIN),
        };

        let (cert, revocation_code, encrypted_revocation_code, hw_privkey, hsm) = do_registration(
            &account_server,
            &setup.signing_key,
            &setup.pin_privkey,
            attestation_ca,
            wrapping_kid.clone(),
        )
        .await
        .expect("Could not process registration message at account server");

        let apple_assertion_counter = match attestation_type {
            AttestationType::Apple => Some(AssertionCounter::from(1)),
            AttestationType::Google => None,
        };

        let repo = WalletUserTestRepo {
            hw_pubkey: *hw_privkey.verifying_key(),
            encrypted_pin_pubkey: setup.encrypted_pin_pubkey.clone(),
            previous_encrypted_pin_pubkey: None,
            challenge: None,
            instruction_sequence_number: 0,
            apple_assertion_counter,
            state: WalletUserState::Active,
            encrypted_revocation_code,
            revocation_registration: None,
            flags: Default::default(),
        };

        let user_state = mock::user_state(
            repo,
            StubWalletFlags::default(),
            hsm,
            wrapping_kid,
            // Not needed in these tests.
            TrustAnchors::empty(),
            mock_status_list_service(),
        );

        (setup, account_server, hw_privkey, cert, revocation_code, user_state)
    }

    async fn do_instruction_challenge<I>(
        account_server: &MockAccountServer,
        hw_privkey: &MockHardwareKey,
        wallet_certificate: WalletCertificate,
        instruction_sequence_number: u64,
        user_state: &MockUserState,
    ) -> Result<Vec<u8>, ChallengeError>
    where
        I: InstructionAndResult,
    {
        let instruction_challenge = hw_privkey
            .sign_instruction_challenge::<I>(
                wallet_certificate
                    .dangerous_parse_unverified()
                    .unwrap()
                    .1
                    .wallet_id
                    .into(),
                instruction_sequence_number,
                wallet_certificate,
            )
            .await;

        account_server
            .instruction_challenge(instruction_challenge, &MockTimeGenerator::epoch(), user_state)
            .await
    }

    async fn do_check_pin(
        account_server: &MockAccountServer,
        pin_privkey: &SigningKey,
        hw_privkey: &MockHardwareKey,
        wallet_certificate: WalletCertificate,
        instruction_result_signing_key: &SigningKey,
        user_state: &mut MockUserState,
    ) -> Result<InstructionResult<()>, anyhow::Error> {
        let challenge = do_instruction_challenge::<CheckPin>(
            account_server,
            hw_privkey,
            wallet_certificate.clone(),
            43,
            user_state,
        )
        .await?;

        user_state.repositories = WalletUserTestRepo {
            challenge: Some(challenge.clone()),
            instruction_sequence_number: 43,
            apple_assertion_counter: match hw_privkey {
                MockHardwareKey::Apple(attested_key) => Some(AssertionCounter::from(*attested_key.next_counter() - 1)),
                MockHardwareKey::Google(_) => None,
            },
            ..user_state.repositories.clone()
        };

        let instruction_error = account_server
            .handle_instruction(
                hw_privkey
                    .sign_instruction(CheckPin, challenge.clone(), 43, pin_privkey, wallet_certificate.clone())
                    .await,
                instruction_result_signing_key,
                &UuidV4AndTimeGenerator,
                &FailingPinPolicy,
                user_state,
            )
            .await
            .expect_err("sequence number mismatch error should result in IncorrectPin error");

        assert_matches!(
            instruction_error,
            InstructionError::IncorrectPin(IncorrectPinData {
                attempts_left_in_round: _,
                is_final_round: _
            })
        );

        user_state.repositories = WalletUserTestRepo {
            instruction_sequence_number: 2,
            ..user_state.repositories.clone()
        };

        let result = account_server
            .handle_instruction(
                hw_privkey
                    .sign_instruction(CheckPin, challenge, 44, pin_privkey, wallet_certificate.clone())
                    .await,
                instruction_result_signing_key,
                &UuidV4AndTimeGenerator,
                &TimeoutPinPolicy,
                user_state,
            )
            .await?;

        Ok(result)
    }

    async fn do_pin_change_start(
        account_server: &MockAccountServer,
        wallet_certificate_setup: &WalletCertificateSetup,
        hw_privkey: &MockHardwareKey,
        wallet_certificate: WalletCertificate,
        instruction_result_signing_key: &SigningKey,
        user_state: &mut MockUserState,
    ) -> (SigningKey, VerifyingKey, Encrypted<VerifyingKey>, WalletCertificate) {
        let new_pin_privkey = SigningKey::generate();
        let new_pin_pubkey = *new_pin_privkey.verifying_key();

        let encrypted_new_pin_pubkey = Encrypter::<VerifyingKey>::encrypt(
            &MockHsm::<HsmError>::default(),
            &pin_pubkey_encryption_key_identifier(&wallet_certificate::mock::ENCRYPTION_KID),
            new_pin_pubkey,
        )
        .await
        .unwrap();

        let challenge = do_instruction_challenge::<ChangePinStart>(
            account_server,
            hw_privkey,
            wallet_certificate.clone(),
            43,
            user_state,
        )
        .await
        .unwrap();

        user_state.repositories = WalletUserTestRepo {
            challenge: Some(challenge.clone()),
            instruction_sequence_number: 2,
            ..user_state.repositories.clone()
        };

        let pop_pin_pubkey = new_pin_privkey.try_sign(challenge.as_slice()).await.unwrap();

        let new_certificate_result = account_server
            .handle_change_pin_start_instruction(
                hw_privkey
                    .sign_instruction(
                        ChangePinStart {
                            pin_pubkey: new_pin_pubkey.into(),
                            pop_pin_pubkey: pop_pin_pubkey.into(),
                        },
                        challenge.clone(),
                        44,
                        &wallet_certificate_setup.pin_privkey,
                        wallet_certificate.clone(),
                    )
                    .await,
                (instruction_result_signing_key, &wallet_certificate_setup.signing_key),
                &UuidV4AndTimeGenerator,
                &TimeoutPinPolicy,
                user_state,
            )
            .await
            .expect("should return instruction result");

        let new_certificate = new_certificate_result
            .parse_and_verify_with_sub(instruction_result_signing_key.verifying_key())
            .expect("Could not parse and verify instruction result")
            .1
            .result;

        (
            new_pin_privkey,
            new_pin_pubkey,
            encrypted_new_pin_pubkey,
            new_certificate,
        )
    }

    #[tokio::test]
    #[rstest]
    async fn test_register(
        #[values(AttestationType::Apple, AttestationType::Google)] attestation_type: AttestationType,
    ) {
        let (setup, account_server, hw_privkey, cert, revocation_code, user_state) =
            setup_and_do_registration(attestation_type).await;

        let (_, cert_data) = cert
            .parse_and_verify_with_sub_by_kid(&HashMap::from([(
                setup.signing_key.kid().try_into().unwrap(),
                PublicKeyRef::from(setup.signing_key.verifying_key()),
            )]))
            .expect("Could not parse and verify wallet certificate");
        assert_eq!(cert_data.iss, account_server.name);
        assert_eq!(cert_data.hw_pubkey.as_inner(), hw_privkey.verifying_key());

        let (wallet_user, _pin_pubkey) = verify_wallet_certificate(
            &cert,
            &HashMap::from([(
                setup.signing_key.kid().try_into().unwrap(),
                PublicKey::from(setup.signing_pubkey),
            )]),
            &KidPair {
                current: wallet_certificate::mock::ENCRYPTION_KID.clone(),
                previous: None,
            },
            PinCheckOptions::default(),
            |wallet_user| wallet_user.encrypted_pin_pubkey.clone(),
            &user_state,
        )
        .await
        .unwrap();

        // Check that what is stored in the database is the returned revocation code, encrypted under the
        // configured key.
        assert_eq!(
            wallet_user.encrypted_revocation_code.kid,
            *wallet_certificate::mock::REVOCATION_CODE_ENCRYPTION_KID
        );
        let expected_encrypted_revocation_code = user_state
            .wallet_user_hsm
            .encrypt_siv(
                &revocation_code_key_identifiers(&wallet_certificate::mock::REVOCATION_CODE_ENCRYPTION_KID),
                Vec::from(revocation_code.as_ref()),
            )
            .await
            .unwrap();
        assert_eq!(
            wallet_user.encrypted_revocation_code.value,
            expected_encrypted_revocation_code
        );
    }

    #[tokio::test]
    #[rstest]
    async fn test_register_invalid_apple_attestation() {
        let wrapping_kid = Kid::try_from("0").unwrap();
        let setup = WalletCertificateSetup::new().await;
        let account_server = mock::setup_account_server(
            &setup.signing_pubkey,
            Kid::try_from(setup.pin_privkey.kid()).unwrap(),
            Default::default(),
        );

        // Have a `MockAppleAttestedKey` be generated under a different CA to make the attestation validation fail.
        let other_apple_mock_ca = MockAttestationCa::generate();

        let error = do_registration(
            &account_server,
            &setup.signing_key,
            &setup.pin_privkey,
            AttestationCa::Apple(&other_apple_mock_ca),
            wrapping_kid,
        )
        .await
        .map(|_| ()) // the return value MockHsm doesn't implement Debug, so discard it
        .expect_err("registering with an invalid Apple attestation should fail");

        assert_matches!(error, RegistrationError::AppleAttestation(_));
    }

    #[tracing_test::traced_test]
    #[tokio::test]
    #[rstest]
    async fn test_register_invalid_android_key_attestation() {
        let wrapping_kid = Kid::try_from("0").unwrap();
        let setup = WalletCertificateSetup::new().await;
        let account_server = mock::setup_account_server(
            &setup.signing_pubkey,
            Kid::try_from(setup.pin_privkey.kid()).unwrap(),
            Default::default(),
        );

        // Generate the Google certificate chain using a different set of CAs to make the attestation validation fail.
        let other_android_mock_ca_chain = MockCaChain::generate(1);

        let error = do_registration(
            &account_server,
            &setup.signing_key,
            &setup.pin_privkey,
            AttestationCa::Google(&other_android_mock_ca_chain),
            wrapping_kid.clone(),
        )
        .await
        .map(|_| ())
        .expect_err("registering with an invalid Android attestation should fail");

        assert_matches!(error, RegistrationError::AndroidKeyAttestation(_));
        assert!(logs_contain("rejected Android attested key because"));
    }

    #[tokio::test]
    #[rstest]
    async fn test_register_android_play_integrity_client_error() {
        let wrapping_kid = Kid::try_from("0").unwrap();
        let setup = WalletCertificateSetup::new().await;
        let mut account_server = mock::setup_account_server(
            &setup.signing_pubkey,
            Kid::try_from(setup.pin_privkey.kid()).unwrap(),
            Default::default(),
        );

        // Have the Play Integrity client return an error.
        account_server.play_integrity_client.has_error = true;

        let error = do_registration(
            &account_server,
            &setup.signing_key,
            &setup.pin_privkey,
            AttestationCa::Google(&MOCK_GOOGLE_CA_CHAIN),
            wrapping_kid,
        )
        .await
        .map(|_| ())
        .expect_err("registering should fail when the Play Integrity API fails to decode the token");

        assert_matches!(
            error,
            RegistrationError::AndroidAppAttestation(AndroidAppAttestationError::DecodeIntegrityToken)
        );
    }

    #[tracing_test::traced_test]
    #[tokio::test]
    #[rstest]
    async fn test_register_invalid_android_integrity_verdict() {
        let wrapping_kid = Kid::try_from("0").unwrap();
        let setup = WalletCertificateSetup::new().await;
        let mut account_server = mock::setup_account_server(
            &setup.signing_pubkey,
            Kid::try_from(setup.pin_privkey.kid()).unwrap(),
            Default::default(),
        );

        // Have the Play Integrity API expect a different package name.
        account_server.play_integrity_client = MockPlayIntegrityClient::new(
            "com.example.other".to_string(),
            account_server.play_integrity_client.certificate_hashes,
        );

        let error = do_registration(
            &account_server,
            &setup.signing_key,
            &setup.pin_privkey,
            AttestationCa::Google(&MOCK_GOOGLE_CA_CHAIN),
            wrapping_kid,
        )
        .await
        .map(|_| ())
        .expect_err("registering with an invalid Android Integrity Verdict should fail");

        assert_matches!(
            error,
            RegistrationError::AndroidAppAttestation(AndroidAppAttestationError::IntegrityVerdict(_))
        );
        assert!(logs_contain("rejected Android app attestation with integrity verdict"));
    }

    #[tokio::test]
    #[rstest]
    async fn test_challenge_request_error_signature_type_mismatch(
        #[values(AttestationType::Apple, AttestationType::Google)] attestation_type: AttestationType,
    ) {
        let (_setup, account_server, _hw_privkey, cert, _revocation_code, user_state) =
            setup_and_do_registration(attestation_type).await;

        // Create a hardware key that is the opposite type of the one used during registration.
        let wrong_hw_privkey = match attestation_type {
            AttestationType::Apple => MockHardwareKey::Google(SigningKey::generate()),
            AttestationType::Google => MockHardwareKey::Apple(MockAppleAttestedKey::new_random(
                account_server.apple_config.app_identifier.clone(),
            )),
        };

        let error = do_instruction_challenge::<CheckPin>(&account_server, &wrong_hw_privkey, cert, 43, &user_state)
            .await
            .expect_err(
                "requesting a challenge with a different signature type than used during registration should fail",
            );

        assert_matches!(
            error,
            ChallengeError::Validation(wallet_account::error::DecodeError::SignatureTypeMismatch { .. })
        )
    }

    #[tokio::test]
    #[rstest]
    async fn test_challenge_request_error_apple_assertion_counter() {
        let (_setup, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(AttestationType::Apple).await;
        user_state.repositories.apple_assertion_counter = Some(AssertionCounter::from(200));

        let error = do_instruction_challenge::<CheckPin>(&account_server, &hw_privkey, cert, 43, &user_state)
            .await
            .expect_err(
                "requesting a challenge with a different signature type than used during registration should fail",
            );

        assert_matches!(
            error,
            ChallengeError::Validation(wallet_account::error::DecodeError::Assertion(
                AssertionError::Validation(AssertionValidationError::CounterTooLow { .. })
            ))
        )
    }

    #[tokio::test]
    #[rstest]
    async fn valid_instruction_challenge_should_verify(
        #[values(AttestationType::Apple, AttestationType::Google)] attestation_type: AttestationType,
    ) {
        let (setup, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(attestation_type).await;

        let challenge_request = hw_privkey
            .sign_instruction_challenge::<CheckPin>(
                cert.dangerous_parse_unverified().unwrap().1.wallet_id.into(),
                1,
                cert.clone(),
            )
            .await;

        let challenge = account_server
            .instruction_challenge(challenge_request, &MockTimeGenerator::epoch(), &user_state)
            .await
            .unwrap();

        user_state.repositories.challenge = Some(challenge.clone());

        let tx = user_state.repositories.begin_transaction().await.unwrap();
        let wallet_user = user_state
            .repositories
            .find_wallet_user_by_wallet_id(&tx, &"0".to_owned().into())
            .await
            .unwrap();
        tx.commit().await.unwrap();

        if let QueryResult::Found(user) = wallet_user {
            let instruction = hw_privkey
                .sign_instruction(CheckPin, challenge, 44, &setup.pin_privkey, cert)
                .await;
            let _ = account_server
                .verify_instruction(
                    &instruction,
                    &user,
                    user.encrypted_pin_pubkey.clone(),
                    &MockTimeGenerator::epoch(),
                    &user_state.wallet_user_hsm,
                )
                .await
                .expect("instruction should be valid");
        } else {
            panic!("user should be found")
        }
    }

    #[tokio::test]
    #[rstest]
    async fn instruction_request_for_revoked_user_should_fail(
        #[values(AttestationType::Apple, AttestationType::Google)] attestation_type: AttestationType,
    ) {
        let (_setup, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(attestation_type).await;

        user_state.repositories.revocation_registration = Some(RevocationRegistration {
            reason: RevocationReason::AdminRequest,
            date_time: Utc::now(),
        });

        let challenge_request = hw_privkey
            .sign_instruction_challenge::<CheckPin>(
                cert.dangerous_parse_unverified().unwrap().1.wallet_id.into(),
                1,
                cert.clone(),
            )
            .await;

        let err = account_server
            .instruction_challenge(challenge_request, &MockTimeGenerator::epoch(), &user_state)
            .await
            .unwrap_err();

        assert_matches!(
            err,
            ChallengeError::AccountIsRevoked(AccountRevokedData {
                revocation_reason: RevocationReason::AdminRequest,
                ..
            })
        );
    }

    #[tokio::test]
    #[rstest]
    async fn wrong_instruction_challenge_should_not_verify(
        #[values(AttestationType::Apple, AttestationType::Google)] attestation_type: AttestationType,
    ) {
        let (setup, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(attestation_type).await;

        let challenge_request = hw_privkey
            .sign_instruction_challenge::<CheckPin>(
                cert.dangerous_parse_unverified().unwrap().1.wallet_id.into(),
                1,
                cert.clone(),
            )
            .await;

        let challenge = account_server
            .instruction_challenge(challenge_request, &MockTimeGenerator::epoch(), &user_state)
            .await
            .unwrap();

        user_state.repositories.challenge = Some(random_bytes(32));

        let tx = user_state.repositories.begin_transaction().await.unwrap();
        let wallet_user = user_state
            .repositories
            .find_wallet_user_by_wallet_id(&tx, &"0".to_owned().into())
            .await
            .unwrap();
        tx.commit().await.unwrap();

        if let QueryResult::Found(user) = wallet_user {
            let instruction = hw_privkey
                .sign_instruction(CheckPin, challenge, 44, &setup.pin_privkey, cert)
                .await;
            let error = account_server
                .verify_instruction(
                    &instruction,
                    &user,
                    user.encrypted_pin_pubkey.clone(),
                    &MockTimeGenerator::epoch(),
                    &user_state.wallet_user_hsm,
                )
                .await
                .expect_err("instruction should not be valid");

            match attestation_type {
                AttestationType::Apple => {
                    assert_matches!(
                        error,
                        InstructionValidationError::VerificationFailed(wallet_account::error::DecodeError::Assertion(
                            AssertionError::Validation(AssertionValidationError::ChallengeMismatch)
                        ))
                    );
                }
                AttestationType::Google => {
                    assert_matches!(
                        error,
                        InstructionValidationError::VerificationFailed(
                            wallet_account::error::DecodeError::ChallengeMismatch
                        )
                    );
                }
            };
        } else {
            panic!("user should be found")
        }
    }

    fn expired_at_epoch_timestamp() -> DateTime<Utc> {
        Utc.timestamp_nanos(-1)
    }

    #[tokio::test]
    #[rstest]
    async fn expired_instruction_challenge_should_not_verify(
        #[values(AttestationType::Apple, AttestationType::Google)] attestation_type: AttestationType,
    ) {
        let (setup, account_server, hw_privkey, cert, _revocation_code, user_state) =
            setup_and_do_registration(attestation_type).await;

        let challenge_request = hw_privkey
            .sign_instruction_challenge::<CheckPin>(
                cert.dangerous_parse_unverified().unwrap().1.wallet_id.into(),
                1,
                cert.clone(),
            )
            .await;

        let challenge = account_server
            .instruction_challenge(challenge_request, &MockTimeGenerator::epoch(), &user_state)
            .await
            .unwrap();

        let tx = user_state.repositories.begin_transaction().await.unwrap();
        let wallet_user = user_state
            .repositories
            .find_wallet_user_by_wallet_id(&tx, &"0".to_owned().into())
            .await
            .unwrap();

        if let QueryResult::Found(mut user) = wallet_user {
            user.instruction_challenge = Some(InstructionChallenge {
                bytes: challenge.clone(),
                expiration_date_time: expired_at_epoch_timestamp(),
            });

            let instruction = hw_privkey
                .sign_instruction(CheckPin, challenge, 44, &setup.pin_privkey, cert)
                .await;
            let error = account_server
                .verify_instruction(
                    &instruction,
                    &user,
                    user.encrypted_pin_pubkey.clone(),
                    &MockTimeGenerator::epoch(),
                    &user_state.wallet_user_hsm,
                )
                .await
                .expect_err("instruction should not be valid");

            assert_matches!(error, InstructionValidationError::ChallengeTimeout);
        } else {
            panic!("user should be found")
        }
    }

    #[tokio::test]
    #[rstest]
    async fn valid_hw_signed_instruction_challenge_should_verify(
        #[values(AttestationType::Apple, AttestationType::Google)] attestation_type: AttestationType,
    ) {
        let (_, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(attestation_type).await;

        let challenge_request = hw_privkey
            .sign_instruction_challenge::<PairTransfer>(
                cert.dangerous_parse_unverified().unwrap().1.wallet_id.into(),
                1,
                cert.clone(),
            )
            .await;

        let challenge = account_server
            .instruction_challenge(challenge_request, &MockTimeGenerator::epoch(), &user_state)
            .await
            .unwrap();

        user_state.repositories.challenge = Some(challenge.clone());

        let tx = user_state.repositories.begin_transaction().await.unwrap();
        let wallet_user = user_state
            .repositories
            .find_wallet_user_by_wallet_id(&tx, &"0".to_owned().into())
            .await
            .unwrap();
        tx.commit().await.unwrap();

        let user = wallet_user.unwrap_found();

        let instruction = hw_privkey
            .sign_hw_signed_instruction(CheckPin, challenge, 44, cert)
            .await;

        let _ = account_server
            .verify_hw_signed_instruction(&instruction, &user, &MockTimeGenerator::epoch())
            .expect("instruction should be valid");
    }

    #[tokio::test]
    #[rstest]
    async fn wrong_hw_signed_instruction_challenge_should_not_verify(
        #[values(AttestationType::Apple, AttestationType::Google)] attestation_type: AttestationType,
    ) {
        let (_, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(attestation_type).await;

        let challenge_request = hw_privkey
            .sign_instruction_challenge::<CheckPin>(
                cert.dangerous_parse_unverified().unwrap().1.wallet_id.into(),
                1,
                cert.clone(),
            )
            .await;

        let challenge = account_server
            .instruction_challenge(challenge_request, &MockTimeGenerator::epoch(), &user_state)
            .await
            .unwrap();

        user_state.repositories.challenge = Some(random_bytes(32));

        let tx = user_state.repositories.begin_transaction().await.unwrap();
        let wallet_user = user_state
            .repositories
            .find_wallet_user_by_wallet_id(&tx, &"0".to_owned().into())
            .await
            .unwrap();
        tx.commit().await.unwrap();

        let user = wallet_user.unwrap_found();

        let instruction = hw_privkey
            .sign_hw_signed_instruction(CheckPin, challenge, 44, cert)
            .await;

        let error = account_server
            .verify_hw_signed_instruction(&instruction, &user, &MockTimeGenerator::epoch())
            .expect_err("instruction should not be valid");

        match attestation_type {
            AttestationType::Apple => {
                assert_matches!(
                    error,
                    InstructionValidationError::VerificationFailed(wallet_account::error::DecodeError::Assertion(
                        AssertionError::Validation(AssertionValidationError::ChallengeMismatch)
                    ))
                );
            }
            AttestationType::Google => {
                assert_matches!(
                    error,
                    InstructionValidationError::VerificationFailed(
                        wallet_account::error::DecodeError::ChallengeMismatch
                    )
                );
            }
        };
    }

    #[tokio::test]
    #[rstest]
    async fn expired_hw_signed_instruction_challenge_should_not_verify(
        #[values(AttestationType::Apple, AttestationType::Google)] attestation_type: AttestationType,
    ) {
        let (_, account_server, hw_privkey, cert, _revocation_code, user_state) =
            setup_and_do_registration(attestation_type).await;

        let challenge_request = hw_privkey
            .sign_instruction_challenge::<PairTransfer>(
                cert.dangerous_parse_unverified().unwrap().1.wallet_id.into(),
                1,
                cert.clone(),
            )
            .await;

        let challenge = account_server
            .instruction_challenge(challenge_request, &MockTimeGenerator::epoch(), &user_state)
            .await
            .unwrap();

        let transfer_session_id = Uuid::new_v4();
        let app_version = Version::parse("1.0.0").unwrap();

        let tx = user_state.repositories.begin_transaction().await.unwrap();
        let mut user = user_state
            .repositories
            .find_wallet_user_by_wallet_id(&tx, &"0".to_owned().into())
            .await
            .unwrap()
            .unwrap_found();

        user.instruction_challenge = Some(InstructionChallenge {
            bytes: challenge.clone(),
            expiration_date_time: expired_at_epoch_timestamp(),
        });

        let instruction = hw_privkey
            .sign_hw_signed_instruction(
                PairTransfer {
                    transfer_session_id,
                    app_version,
                },
                challenge,
                44,
                cert,
            )
            .await;

        let error = account_server
            .verify_hw_signed_instruction(&instruction, &user, &MockTimeGenerator::epoch())
            .expect_err("instruction should not be valid");

        assert_matches!(error, InstructionValidationError::ChallengeTimeout);
    }

    #[tokio::test]
    #[rstest]
    async fn test_check_pin(
        #[values(AttestationType::Apple, AttestationType::Google)] attestation_type: AttestationType,
    ) {
        let (setup, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(attestation_type).await;
        user_state.repositories.instruction_sequence_number = 42;

        let instruction_result_signing_key = SigningKey::generate();

        let challenge_error =
            do_instruction_challenge::<CheckPin>(&account_server, &hw_privkey, cert.clone(), 9, &user_state)
                .await
                .expect_err("should return instruction sequence number mismatch error");

        assert_matches!(
            challenge_error,
            ChallengeError::Validation(wallet_account::error::DecodeError::SequenceNumberMismatch)
        );

        let instruction_result = do_check_pin(
            &account_server,
            &setup.pin_privkey,
            &hw_privkey,
            cert,
            &instruction_result_signing_key,
            &mut user_state,
        )
        .await
        .expect("should return unit instruction result");

        instruction_result
            .parse_and_verify_with_sub(instruction_result_signing_key.verifying_key())
            .expect("Could not parse and verify instruction result");
    }

    #[tokio::test]
    async fn test_change_pin_start_commit() {
        let (setup, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(AttestationType::Google).await;
        user_state.repositories.instruction_sequence_number = 42;

        let instruction_result_signing_key = SigningKey::generate();

        let (new_pin_privkey, _new_pin_pubkey, encrypted_new_pin_pubkey, new_cert) = do_pin_change_start(
            &account_server,
            &setup,
            &hw_privkey,
            cert.clone(),
            &instruction_result_signing_key,
            &mut user_state,
        )
        .await;

        verify_wallet_certificate(
            &new_cert,
            &HashMap::from([(
                setup.signing_key.kid().try_into().unwrap(),
                PublicKey::from(setup.signing_pubkey),
            )]),
            &KidPair {
                current: wallet_certificate::mock::ENCRYPTION_KID.clone(),
                previous: None,
            },
            PinCheckOptions::default(),
            |wallet_user| wallet_user.encrypted_pin_pubkey.clone(),
            &user_state,
        )
        .await
        .expect_err("verifying with the old pin_pubkey should fail");

        user_state.repositories.encrypted_pin_pubkey = encrypted_new_pin_pubkey.clone();

        verify_wallet_certificate(
            &new_cert,
            &HashMap::from([(
                setup.signing_key.kid().try_into().unwrap(),
                PublicKey::from(setup.signing_pubkey),
            )]),
            &KidPair {
                current: wallet_certificate::mock::ENCRYPTION_KID.clone(),
                previous: None,
            },
            PinCheckOptions::default(),
            |wallet_user| wallet_user.encrypted_pin_pubkey.clone(),
            &user_state,
        )
        .await
        .expect("verifying with the new pin_pubkey should succeed");

        let challenge = do_instruction_challenge::<ChangePinCommit>(
            &account_server,
            &hw_privkey,
            new_cert.clone(),
            45,
            &user_state,
        )
        .await
        .unwrap();

        user_state.repositories = WalletUserTestRepo {
            challenge: Some(challenge.clone()),
            previous_encrypted_pin_pubkey: Some(setup.encrypted_pin_pubkey.clone()),
            ..user_state.repositories.clone()
        };

        account_server
            .handle_instruction(
                hw_privkey
                    .sign_instruction(
                        ChangePinCommit {},
                        challenge.clone(),
                        46,
                        &setup.pin_privkey,
                        cert.clone(),
                    )
                    .await,
                &instruction_result_signing_key,
                &UuidV4AndTimeGenerator,
                &TimeoutPinPolicy,
                &user_state,
            )
            .await
            .expect_err("should fail for old pin");

        user_state.repositories = WalletUserTestRepo {
            encrypted_pin_pubkey: encrypted_new_pin_pubkey.clone(),
            previous_encrypted_pin_pubkey: Some(setup.encrypted_pin_pubkey.clone()),
            challenge: Some(challenge.clone()),
            ..user_state.repositories.clone()
        };
        let instruction_result = account_server
            .handle_instruction(
                hw_privkey
                    .sign_instruction(
                        ChangePinCommit {},
                        challenge.clone(),
                        46,
                        &new_pin_privkey,
                        new_cert.clone(),
                    )
                    .await,
                &instruction_result_signing_key,
                &UuidV4AndTimeGenerator,
                &TimeoutPinPolicy,
                &user_state,
            )
            .await
            .expect("should return instruction result");

        instruction_result
            .parse_and_verify_with_sub(instruction_result_signing_key.verifying_key())
            .expect("Could not parse and verify instruction result");

        user_state.repositories = WalletUserTestRepo {
            encrypted_pin_pubkey: encrypted_new_pin_pubkey.clone(),
            previous_encrypted_pin_pubkey: None,
            challenge: Some(challenge.clone()),
            ..user_state.repositories.clone()
        };
        account_server
            .handle_instruction(
                hw_privkey
                    .sign_instruction(ChangePinCommit {}, challenge, 46, &new_pin_privkey, new_cert.clone())
                    .await,
                &instruction_result_signing_key,
                &UuidV4AndTimeGenerator,
                &TimeoutPinPolicy,
                &user_state,
            )
            .await
            .expect("committing double should succeed");

        do_check_pin(
            &account_server,
            &new_pin_privkey,
            &hw_privkey,
            new_cert,
            &instruction_result_signing_key,
            &mut user_state,
        )
        .await
        .expect("should be able to send CheckPin instruction with the new certificate");
    }

    #[tokio::test]
    async fn test_change_pin_start_invalid_pop() {
        let (setup, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(AttestationType::Google).await;
        user_state.repositories.instruction_sequence_number = 42;

        let instruction_result_signing_key = SigningKey::generate();

        let new_pin_privkey = SigningKey::generate();
        let new_pin_pubkey = *new_pin_privkey.verifying_key();

        let challenge =
            do_instruction_challenge::<ChangePinStart>(&account_server, &hw_privkey, cert.clone(), 43, &user_state)
                .await
                .unwrap();

        let pop_pin_pubkey = new_pin_privkey.try_sign(random_bytes(32).as_slice()).await.unwrap();

        user_state.repositories = WalletUserTestRepo {
            challenge: Some(challenge.clone()),
            instruction_sequence_number: 2,
            ..user_state.repositories
        };

        let error = account_server
            .handle_change_pin_start_instruction(
                hw_privkey
                    .sign_instruction(
                        ChangePinStart {
                            pin_pubkey: new_pin_pubkey.into(),
                            pop_pin_pubkey: pop_pin_pubkey.into(),
                        },
                        challenge,
                        44,
                        &setup.pin_privkey,
                        cert.clone(),
                    )
                    .await,
                (&instruction_result_signing_key, &setup.signing_key),
                &UuidV4AndTimeGenerator,
                &TimeoutPinPolicy,
                &user_state,
            )
            .await
            .expect_err("should return instruction error for invalid PoP");

        assert_matches!(
            error,
            InstructionError::Validation(InstructionValidationError::ChallengeMismatch)
        );
    }

    #[tokio::test]
    async fn test_change_pin_start_rollback() {
        let (setup, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(AttestationType::Google).await;
        user_state.repositories.instruction_sequence_number = 42;

        let instruction_result_signing_key = SigningKey::generate();

        let (new_pin_privkey, _new_pin_pubkey, _encrypted_new_pin_pubkey, new_cert) = do_pin_change_start(
            &account_server,
            &setup,
            &hw_privkey,
            cert.clone(),
            &instruction_result_signing_key,
            &mut user_state,
        )
        .await;

        let challenge =
            do_instruction_challenge::<ChangePinRollback>(&account_server, &hw_privkey, cert.clone(), 45, &user_state)
                .await
                .unwrap();

        user_state.repositories = WalletUserTestRepo {
            challenge: Some(challenge.clone()),
            previous_encrypted_pin_pubkey: Some(setup.encrypted_pin_pubkey.clone()),
            ..user_state.repositories.clone()
        };
        account_server
            .handle_change_pin_rollback_instruction(
                hw_privkey
                    .sign_instruction(
                        ChangePinRollback {},
                        challenge.clone(),
                        46,
                        &new_pin_privkey,
                        new_cert.clone(),
                    )
                    .await,
                &instruction_result_signing_key,
                &UuidV4AndTimeGenerator,
                &TimeoutPinPolicy,
                &user_state,
            )
            .await
            .expect_err("should fail for new pin");

        user_state.repositories = WalletUserTestRepo {
            challenge: Some(challenge.clone()),
            previous_encrypted_pin_pubkey: Some(setup.encrypted_pin_pubkey.clone()),
            ..user_state.repositories.clone()
        };
        account_server
            .handle_change_pin_rollback_instruction(
                hw_privkey
                    .sign_instruction(
                        ChangePinRollback {},
                        challenge.clone(),
                        46,
                        &setup.pin_privkey,
                        cert.clone(),
                    )
                    .await,
                &instruction_result_signing_key,
                &UuidV4AndTimeGenerator,
                &TimeoutPinPolicy,
                &user_state,
            )
            .await
            .expect("should succeed for old pin");

        user_state.repositories = WalletUserTestRepo {
            challenge: Some(challenge.clone()),
            previous_encrypted_pin_pubkey: None,
            ..user_state.repositories.clone()
        };
        let instruction_result = account_server
            .handle_change_pin_rollback_instruction(
                hw_privkey
                    .sign_instruction(
                        ChangePinRollback {},
                        challenge.clone(),
                        47,
                        &setup.pin_privkey,
                        cert.clone(),
                    )
                    .await,
                &instruction_result_signing_key,
                &UuidV4AndTimeGenerator,
                &TimeoutPinPolicy,
                &user_state,
            )
            .await
            .expect("should return instruction result for old pin");

        instruction_result
            .parse_and_verify_with_sub(instruction_result_signing_key.verifying_key())
            .expect("Could not parse and verify instruction result");

        // Check that checking the PIN with the new certificate now fails
        user_state.repositories = WalletUserTestRepo {
            challenge: Some(challenge.clone()),
            ..user_state.repositories.clone()
        };
        let instruction_error = account_server
            .handle_instruction(
                hw_privkey
                    .sign_instruction(CheckPin, challenge, 48, &setup.pin_privkey, new_cert)
                    .await,
                &instruction_result_signing_key,
                &UuidV4AndTimeGenerator,
                &FailingPinPolicy,
                &user_state,
            )
            .await
            .expect_err("checking PIN with new certificate after PIN change was reverted should error");

        assert_matches!(
            instruction_error,
            InstructionError::WalletCertificate(WalletCertificateError::PinPubKeyMismatch)
        );

        // With the old certificate, PIN checking should work.
        do_check_pin(
            &account_server,
            &setup.pin_privkey,
            &hw_privkey,
            cert,
            &instruction_result_signing_key,
            &mut user_state,
        )
        .await
        .expect("should be able to send CheckPin instruction with old certificate");
    }

    #[tokio::test]
    async fn test_change_pin_no_other_instructions_allowed() {
        let (setup, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(AttestationType::Google).await;
        user_state.repositories.instruction_sequence_number = 42;
        let instruction_result_signing_key = SigningKey::generate();

        let (_new_pin_privkey, _new_pin_pubkey, encrypted_new_pin_pubkey, _new_cert) = do_pin_change_start(
            &account_server,
            &setup,
            &hw_privkey,
            cert.clone(),
            &instruction_result_signing_key,
            &mut user_state,
        )
        .await;

        user_state.repositories.previous_encrypted_pin_pubkey = Some(encrypted_new_pin_pubkey);
        let error = do_check_pin(
            &account_server,
            &setup.pin_privkey,
            &hw_privkey,
            cert,
            &instruction_result_signing_key,
            &mut user_state,
        )
        .await
        .expect_err("other instructions than change_pin_commit and change_pin_rollback are not allowed");
        assert_eq!(
            "instruction validation error: pin change is in progress",
            error.to_string()
        );
    }

    #[tokio::test]
    #[rstest]
    async fn test_start_pin_recovery(
        #[values(WalletUserState::Active, WalletUserState::Blocked, WalletUserState::RecoveringPin)]
        account_state: WalletUserState,
    ) {
        let (setup, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(AttestationType::Google).await;
        user_state.repositories.instruction_sequence_number = 42;

        let challenge =
            do_instruction_challenge::<ChangePinStart>(&account_server, &hw_privkey, cert.clone(), 43, &user_state)
                .await
                .unwrap();

        user_state.repositories = WalletUserTestRepo {
            challenge: Some(challenge.clone()),
            state: account_state,
            ..user_state.repositories
        };

        let new_pin_privkey = SigningKey::generate();
        let new_pin_pubkey = *new_pin_privkey.verifying_key();

        let instruction = StartPinRecovery {
            issuance_instruction: PerformIssuance {
                key_requests: vec_nonempty![IssuanceKeySetRequest {
                    key_count: NonZeroU8::MIN,
                    proof_nonce: Some(Nonce::from("nonce".to_string())),
                }],
            },
            pin_pubkey: new_pin_pubkey.into(),
        };
        let instruction = hw_privkey
            .sign_instruction(instruction, challenge, 46, &new_pin_privkey, cert)
            .await;

        let instruction_result_signing_key = SigningKey::generate();

        let result = account_server
            .handle_start_pin_recovery_instruction(
                instruction,
                (&instruction_result_signing_key, &setup.signing_key),
                &UuidV4AndTimeGenerator,
                &user_state,
            )
            .await
            .unwrap()
            .dangerous_parse_unverified()
            .unwrap()
            .1
            .result;

        user_state.repositories = WalletUserTestRepo {
            encrypted_pin_pubkey: Encrypter::encrypt(
                &user_state.wallet_user_hsm,
                &pin_pubkey_encryption_key_identifier(&wallet_certificate::mock::ENCRYPTION_KID),
                new_pin_pubkey,
            )
            .await
            .unwrap(),
            state: WalletUserState::Active,
            ..user_state.repositories
        };

        verify_wallet_certificate(
            &result.certificate,
            &HashMap::from([(
                setup.signing_key.kid().try_into().unwrap(),
                PublicKey::from(setup.signing_pubkey),
            )]),
            &KidPair {
                current: wallet_certificate::mock::ENCRYPTION_KID.clone(),
                previous: None,
            },
            PinCheckOptions::default(),
            |wallet_user| wallet_user.encrypted_pin_pubkey.clone(),
            &user_state,
        )
        .await
        .expect("verifying wallet certificate with the new pin_pubkey should succeed");

        do_check_pin(
            &account_server,
            &new_pin_privkey,
            &hw_privkey,
            result.certificate,
            &instruction_result_signing_key,
            &mut user_state,
        )
        .await
        .expect("checking new pin should succeed");
    }

    #[tokio::test]
    async fn test_start_pin_recovery_repository_changes() {
        let (setup, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(AttestationType::Google).await;
        user_state.repositories.instruction_sequence_number = 42;

        let challenge =
            do_instruction_challenge::<ChangePinStart>(&account_server, &hw_privkey, cert.clone(), 43, &user_state)
                .await
                .unwrap();

        user_state.repositories = WalletUserTestRepo {
            challenge: Some(challenge.clone()),
            state: WalletUserState::Active,
            ..user_state.repositories
        };

        let new_pin_privkey = SigningKey::generate();
        let new_pin_pubkey = *new_pin_privkey.verifying_key();

        // Setup the two instructions that the wallet sends during PIN recovery
        let issue_wia_instruction = IssueWia {
            aud: "aud".to_string(),
            nonce: Some(Nonce::from("nonce".to_string())),
        };
        let issue_wia_instruction = hw_privkey
            .sign_instruction(
                issue_wia_instruction,
                challenge.clone(),
                46,
                &setup.pin_privkey,
                cert.clone(),
            )
            .await;

        let pin_recovery_instruction = StartPinRecovery {
            issuance_instruction: PerformIssuance {
                key_requests: vec_nonempty![IssuanceKeySetRequest {
                    key_count: NonZeroU8::MIN,
                    proof_nonce: Some(Nonce::from("nonce".to_string())),
                }],
            },
            pin_pubkey: new_pin_pubkey.into(),
        };
        let pin_recovery_instruction = hw_privkey
            .sign_instruction(pin_recovery_instruction, challenge, 47, &new_pin_privkey, cert)
            .await;

        // Setup the expectations for PIN recovery
        let mut repositories = MockTransactionalWalletUserRepository::new();
        repositories
            .expect_find_wallet_user_by_wallet_id()
            .times(2)
            .returning(move |transaction, wallet_id| {
                user_state
                    .repositories
                    .find_wallet_user_by_wallet_id(transaction, wallet_id)
                    .now_or_never()
                    .unwrap()
            });
        repositories
            .expect_clear_instruction_challenge()
            .times(2)
            .returning(|_, _| Ok(()));
        repositories
            .expect_reset_unsuccessful_pin_entries()
            .times(3)
            .returning(|_, _| Ok(()));
        repositories
            .expect_update_instruction_sequence_number()
            .times(2)
            .returning(|_, _, _| Ok(()));
        repositories
            .expect_begin_transaction()
            .times(7)
            .returning(|| Ok(MockTransaction));
        repositories.expect_store_wia_id().once().returning(|_, _, _| Ok(()));
        repositories
            .expect_delete_all_blocked_keys()
            .times(1)
            .returning(|_, _| Ok(()));
        repositories
            .expect_change_pin()
            .times(1)
            .returning(move |_, _, _, state| {
                assert_eq!(state, WalletUserState::RecoveringPin);
                Ok(())
            });
        repositories.expect_save_keys().times(1).returning(move |_, _| Ok(()));

        let user_state = UserState {
            repositories,
            flags: StubWalletFlags::default(),
            wallet_user_hsm: user_state.wallet_user_hsm,
            wia_issuer: user_state.wia_issuer,
            wia_status_tracking_validity: Duration::from_hours(24),
            key_attestation_key_pair: user_state.key_attestation_key_pair,
            key_attestation_certification: user_state.key_attestation_certification,
            key_storage_status_tracking_validity: user_state.key_storage_status_tracking_validity,
            attestation_wrapping_kids: user_state.attestation_wrapping_kids,
            pid_issuer_trust_anchors: user_state.pid_issuer_trust_anchors,
            wia_status_list: user_state.wia_status_list,
            key_storage_status_list: user_state.key_storage_status_list,
        };

        let instruction_result_signing_key = SigningKey::generate();

        account_server
            .handle_instruction(
                issue_wia_instruction,
                &instruction_result_signing_key,
                &UuidV4AndTimeGenerator,
                &TimeoutPinPolicy,
                &user_state,
            )
            .await
            .unwrap();

        account_server
            .handle_start_pin_recovery_instruction(
                pin_recovery_instruction,
                (&instruction_result_signing_key, &setup.signing_key),
                &UuidV4AndTimeGenerator,
                &user_state,
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn test_transfer_in_progress_no_other_instructions_allowed() {
        let (setup, account_server, hw_privkey, cert, _revocation_code, mut user_state) =
            setup_and_do_registration(AttestationType::Google).await;

        let challenge = do_instruction_challenge::<Sign>(&account_server, &hw_privkey, cert.clone(), 45, &user_state)
            .await
            .unwrap();

        user_state.repositories = WalletUserTestRepo {
            challenge: Some(challenge.clone()),
            instruction_sequence_number: 43,
            apple_assertion_counter: match &hw_privkey {
                MockHardwareKey::Apple(attested_key) => Some(AssertionCounter::from(*attested_key.next_counter() - 1)),
                MockHardwareKey::Google(_) => None,
            },
            ..user_state.repositories.clone()
        };

        let instruction = hw_privkey
            .sign_instruction(
                Sign {
                    messages_with_identifiers: vec![(random_bytes(32).try_into().unwrap(), vec!["key2".to_string()])],
                },
                challenge,
                46,
                &setup.pin_privkey,
                cert.clone(),
            )
            .await;

        let instruction_result_signing_key = SigningKey::generate();

        user_state.repositories.state = WalletUserState::Transferring;

        let result = account_server
            .handle_instruction(
                instruction,
                &instruction_result_signing_key,
                &UuidV4AndTimeGenerator,
                &TimeoutPinPolicy,
                &user_state,
            )
            .await
            .expect_err("instruction validation should fail when transferring");

        assert_matches!(
            result,
            InstructionError::Validation(InstructionValidationError::TransferInProgress)
        );
    }

    async fn setup_mock_wallet() -> (
        UserState<
            MockTransactionalWalletUserRepository,
            StubWalletFlags,
            MockHsm<HsmError>,
            SigningKey,
            MockStatusListService,
        >,
        WalletCertificateSetup,
        MockAccountServer,
    ) {
        let user_state = user_state(
            MockTransactionalWalletUserRepository::new(),
            StubWalletFlags::default(),
            setup_hsm().await,
            Kid::try_from("my_wrapping_kid".to_string()).unwrap(),
            TrustAnchors::empty(),
            MockStatusListService::default(),
        );
        let setup = WalletCertificateSetup::new().await;
        let account_server = mock::setup_account_server(
            &setup.signing_pubkey,
            Kid::try_from(setup.pin_privkey.kid()).unwrap(),
            Default::default(),
        );

        (user_state, setup, account_server)
    }

    #[tokio::test]
    async fn test_register_challenge_solution_revoked() {
        let (user_state, setup, account_server) = setup_mock_wallet().await;

        // Revoke wallet solution
        user_state.flags.set_solution_revoked().await.unwrap();

        let err = account_server
            .registration_challenge(&setup.signing_key, &user_state, &MockTimeGenerator::default())
            .await
            .expect_err("challenge should fail due to wallet solution revoked");

        assert_matches!(err, ChallengeError::WalletSolutionRevoked);
    }

    #[tokio::test]
    async fn test_register_solution_revoked() {
        let (user_state, setup, account_server) = setup_mock_wallet().await;

        // Get registration challenge
        let challenge = account_server
            .registration_challenge(&SigningKey::generate(), &user_state, &MockTimeGenerator::default())
            .await
            .expect("Could not get registration challenge");

        // Create registration message
        let (attested_key, attestation_data) = MockAppleAttestedKey::new_with_attestation(
            &MOCK_APPLE_CA,
            &challenge,
            account_server.apple_config.environment,
            account_server.apple_config.app_identifier.clone(),
        );
        let registration_message =
            ChallengeResponse::new_apple(&attested_key, attestation_data, &setup.pin_privkey, challenge)
                .await
                .expect("Could not sign new Apple attested registration");

        // Revoke solution
        user_state.flags.set_solution_revoked().await.unwrap();

        // Test register
        let err = account_server
            .register(
                &setup.signing_key,
                registration_message,
                &user_state,
                &MockTimeGenerator::default(),
            )
            .await
            .expect_err("register should fail due to wallet solution revoked");

        assert_matches!(err, RegistrationError::WalletSolutionRevoked);
    }

    #[tokio::test]
    async fn test_challenge_solution_revoked() {
        let (_setup, account_server, hw_privkey, wallet_cert, _revocation_code, user_state) =
            setup_and_do_registration(AttestationType::Apple).await;

        user_state.flags.set_solution_revoked().await.unwrap();

        let err = do_instruction_challenge::<CheckPin>(&account_server, &hw_privkey, wallet_cert, 12, &user_state)
            .await
            .expect_err("challenge should fail due to wallet solution revoked");

        assert_matches!(err, ChallengeError::WalletSolutionRevoked);
    }

    async fn setup_challenge_solution_revoked() -> (
        WalletCertificateSetup,
        MockAccountServer,
        MockHardwareKey,
        WalletCertificate,
        MockUserState,
        Vec<u8>,
    ) {
        let (setup, account_server, hw_privkey, wallet_cert, _revocation_code, mut user_state) =
            setup_and_do_registration(AttestationType::Google).await;

        // Get challenge
        let challenge =
            do_instruction_challenge::<CheckPin>(&account_server, &hw_privkey, wallet_cert.clone(), 12, &user_state)
                .await
                .expect("challenge should succeed");

        // Set challenge
        user_state.repositories = WalletUserTestRepo {
            challenge: Some(challenge.clone()),
            instruction_sequence_number: 12,
            ..user_state.repositories
        };
        // Revoke solution
        user_state.flags.set_solution_revoked().await.unwrap();

        (setup, account_server, hw_privkey, wallet_cert, user_state, challenge)
    }

    #[tokio::test]
    async fn test_instruction_solution_revoked() {
        let (setup, account_server, hw_privkey, wallet_cert, user_state, challenge) =
            setup_challenge_solution_revoked().await;

        let err = account_server
            .handle_instruction(
                hw_privkey
                    .sign_instruction(CheckPin, challenge, 13, &setup.pin_privkey, wallet_cert)
                    .await,
                &setup.signing_key,
                &UuidV4AndTimeGenerator,
                &FailingPinPolicy,
                &user_state,
            )
            .await
            .expect_err("check pin should fail due to wallet solution revoked");

        assert_matches!(err, InstructionError::WalletSolutionRevoked);
    }

    #[tokio::test]
    async fn test_hw_instruction_solution_revoked() {
        let (setup, account_server, hw_privkey, wallet_cert, user_state, challenge) =
            setup_challenge_solution_revoked().await;

        let instruction = ResetTransfer {
            transfer_session_id: Uuid::new_v4(),
        };
        let err = account_server
            .handle_hw_signed_instruction(
                hw_privkey
                    .sign_hw_signed_instruction(instruction, challenge, 13, wallet_cert)
                    .await,
                &setup.signing_key,
                &UuidV4AndTimeGenerator,
                &user_state,
            )
            .await
            .expect_err("reset pin should fail due to wallet solution revoked");

        assert_matches!(err, InstructionError::WalletSolutionRevoked);
    }

    #[tokio::test]
    async fn test_change_pin_start_solution_revoked() {
        let (setup, account_server, hw_privkey, wallet_cert, user_state, challenge) =
            setup_challenge_solution_revoked().await;

        // Create ChangePinStart instruction
        let new_pin_privkey = SigningKey::generate();
        let new_pin_pubkey = *new_pin_privkey.verifying_key();
        let pop_pin_pubkey = new_pin_privkey.try_sign(challenge.as_slice()).await.unwrap();
        let instruction = ChangePinStart {
            pin_pubkey: new_pin_pubkey.into(),
            pop_pin_pubkey: pop_pin_pubkey.into(),
        };

        // Send instruction
        let err = account_server
            .handle_change_pin_start_instruction(
                hw_privkey
                    .sign_instruction(instruction, challenge, 13, &setup.pin_privkey, wallet_cert)
                    .await,
                (&setup.signing_key, &new_pin_privkey),
                &UuidV4AndTimeGenerator,
                &FailingPinPolicy,
                &user_state,
            )
            .await
            .expect_err("change pin start should fail due to wallet solution revoked");

        assert_matches!(err, InstructionError::WalletSolutionRevoked);
    }

    #[tokio::test]
    async fn test_change_pin_rollback_solution_revoked() {
        let (setup, account_server, hw_privkey, wallet_cert, user_state, challenge) =
            setup_challenge_solution_revoked().await;

        let err = account_server
            .handle_change_pin_rollback_instruction(
                hw_privkey
                    .sign_instruction(ChangePinRollback {}, challenge, 13, &setup.pin_privkey, wallet_cert)
                    .await,
                &setup.signing_key,
                &UuidV4AndTimeGenerator,
                &FailingPinPolicy,
                &user_state,
            )
            .await
            .expect_err("change pin start should fail due to wallet solution revoked");

        assert_matches!(err, InstructionError::WalletSolutionRevoked);
    }

    #[tokio::test]
    async fn test_change_pin_recovery_solution_revoked() {
        let (setup, account_server, hw_privkey, wallet_cert, user_state, challenge) =
            setup_challenge_solution_revoked().await;

        // Create ChangePinStart instruction
        let new_pin_privkey = SigningKey::generate();
        let new_pin_pubkey = *new_pin_privkey.verifying_key();
        let instruction = StartPinRecovery {
            issuance_instruction: PerformIssuance {
                key_requests: vec_nonempty![IssuanceKeySetRequest {
                    key_count: NonZeroU8::MIN,
                    proof_nonce: Some(Nonce::from("nonce".to_string())),
                }],
            },
            pin_pubkey: new_pin_pubkey.into(),
        };

        // Send instruction
        let err = account_server
            .handle_start_pin_recovery_instruction(
                hw_privkey
                    .sign_instruction(instruction, challenge, 13, &setup.pin_privkey, wallet_cert)
                    .await,
                (&setup.signing_key, &new_pin_privkey),
                &UuidV4AndTimeGenerator,
                &user_state,
            )
            .await
            .expect_err("start pin recovery should fail due to wallet solution revoked");

        assert_matches!(err, InstructionError::WalletSolutionRevoked);
    }
}
