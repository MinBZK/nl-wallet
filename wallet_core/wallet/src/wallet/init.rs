use std::borrow::Cow;
use std::marker::PhantomData;
use std::sync::Arc;
use std::time::Duration;

use crypto::x509::crl::CertificateCrlVerifier;
#[cfg(any(test, feature = "test"))]
use crypto::x509::crl::mock::MockCertificateCrlVerifier;
#[cfg(feature = "test")]
use crypto::x509::crl::mock::MockCrlFetcher;
use error_category::ErrorCategory;
use error_category::sentry_capture_error;
use futures::try_join;
use http_utils::client::TlsPinningConfig;
use http_utils::reqwest::HttpClient;
use http_utils::reqwest::default_reqwest_client_builder;
use openid4vc::disclosure_session::DisclosureClient;
use openid4vc::disclosure_session::HttpVpMessageClient;
use openid4vc::disclosure_session::VpDisclosureClient;
#[cfg(any(test, feature = "test"))]
use openid4vc::disclosure_session::mock::MockDisclosureClient;
use openid4vc::wallet_issuance::AuthorizationSession;
use openid4vc::wallet_issuance::IssuanceDiscovery;
use openid4vc::wallet_issuance::discovery::HttpIssuanceDiscovery;
#[cfg(any(test, feature = "test"))]
use openid4vc::wallet_issuance::mock::MockIssuanceDiscovery;
use platform_support::attested_key::AttestedKeyHolder;
use platform_support::hw_keystore::HardwareKeyStoreError;
use platform_support::hw_keystore::KeyStoreError;
use platform_support::hw_keystore::hardware::HardwareEncryptionKey;
use platform_support::utils::PlatformUtilities;
use platform_support::utils::UtilitiesError;
use platform_support::utils::hardware::HardwareUtilities;
use reqwest::ClientBuilder;
use token_status_list::verification::client::StatusListClient;
#[cfg(any(test, feature = "test"))]
use token_status_list::verification::client::mock::MockStatusListClient;
use token_status_list::verification::reqwest::HttpStatusListClient;
use tokio::sync::RwLock;
use update_policy_model::update_policy::VersionState;
use wallet_configuration::wallet_config::WalletConfiguration;

use super::KeyHolderType;
use super::PersistedIssuanceSessionData;
use super::PersistedPinRecoverySessionData;
use super::Session;
use super::Wallet;
use super::WalletRegistration;
use super::issuance::SessionState;
use super::issuance::WalletIssuanceSession;
use super::pin_recovery::PinRecoverySession;
#[cfg(any(test, feature = "test"))]
use crate::account_provider::MockAccountProviderClient;
use crate::config::ConfigurationError;
use crate::config::UpdatingConfigurationRepository;
use crate::config::WalletConfigurationRepository;
use crate::config::default_config_server_config;
use crate::config::default_wallet_config;
use crate::config::init_universal_link_base_url;
use crate::lock::WalletLock;
use crate::repository::BackgroundUpdateableRepository;
use crate::repository::Repository;
use crate::storage::DatabaseStorage;
use crate::storage::KeyData;
use crate::storage::KeyFileError;
use crate::storage::RegistrationData;
use crate::storage::Storage;
use crate::storage::StorageError;
use crate::storage::StorageState;
use crate::update_policy::UpdatePolicyRepository;

const DATABASE_NAME: &str = "wallet";
const DEVICE_UNLOCK_RETRY_DELAY: Duration = Duration::from_secs(1);

const REVOCATION_CHECK_FREQUENCY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, thiserror::Error, ErrorCategory)]
#[category(defer)]
pub enum WalletInitError {
    #[error("wallet configuration error")]
    Configuration(#[from] ConfigurationError),

    #[error("platform utilities error: {0}")]
    Utilities(#[from] UtilitiesError),

    #[error("could not initialize database: {0}")]
    Database(#[from] StorageError),

    #[error("could not initialize HTTP client: {0}")]
    #[category(critical)]
    HttpClient(#[from] reqwest::Error),

    #[error("conflicting persisted wallet sessions found")]
    #[category(critical)]
    ConflictingPersistedSessions,
}

#[cfg(feature = "fake_attestation")]
static KEY_HOLDER_ONCE: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();

pub(super) enum RegistrationStatus {
    Unregistered,
    KeyIdentifierGenerated(String),
    Registered(RegistrationData),
}

#[cfg(feature = "fake_attestation")]
async fn init_mock_key_holder() -> platform_support::attested_key::mock::PersistentMockAttestedKeyHolder {
    use apple_app_attest::AttestationEnvironment;
    use platform_support::attested_key::mock::PersistentMockAttestedKeyHolder;

    // Initialize the key holder, but make sure this happens only once.
    KEY_HOLDER_ONCE
        .get_or_init(|| async {
            PersistentMockAttestedKeyHolder::init::<HardwareUtilities>().await;
        })
        .await;

    // Read the Apple attestation environment from an environment variable, defaulting to the development environment.
    let apple_attestation_environment = option_env!("APPLE_ATTESTATION_ENVIRONMENT")
        .map(|environment| match environment {
            "development" => AttestationEnvironment::Development,
            "production" => AttestationEnvironment::Production,
            _ => panic!("Invalid Apple attestation environment"),
        })
        .unwrap_or(AttestationEnvironment::Development);

    PersistentMockAttestedKeyHolder::new_mock_xcode(apple_attestation_environment)
}

impl<APC>
    Wallet<
        WalletConfigurationRepository,
        UpdatePolicyRepository,
        DatabaseStorage<HardwareEncryptionKey>,
        KeyHolderType,
        APC,
        HttpIssuanceDiscovery,
        VpDisclosureClient,
    >
where
    APC: Default,
{
    #[sentry_capture_error]
    pub async fn init_all() -> Result<Self, WalletInitError> {
        init_universal_link_base_url();

        // When using fake attestations, initialize the key holder, but make sure this happens only once.
        let key_holder = cfg_select! {
            feature = "fake_attestation" => init_mock_key_holder().await,
            _ => platform_support::attested_key::hardware::HardwareAttestedKeyHolder::default(),
        };

        let update_policy_repository = UpdatePolicyRepository::init();

        let storage_path = HardwareUtilities::storage_path().await?;
        let storage = DatabaseStorage::<HardwareEncryptionKey>::new(Cow::Borrowed(DATABASE_NAME), storage_path.clone());
        let config_repository = UpdatingConfigurationRepository::init(
            storage_path.clone(),
            default_config_server_config(),
            default_wallet_config(),
        )
        .await?;

        let repositories = WalletRepositories {
            config_repository,
            update_policy_repository,
        };

        let wallet_clients = WalletClients::new()?;

        Self::init_registration(storage, key_holder, repositories, wallet_clients).await
    }
}

#[derive(Debug)]
pub struct WalletRepositories<CR, UR> {
    pub config_repository: CR,
    pub update_policy_repository: UR,
}

#[derive(Debug)]
pub struct WalletClients<APC, CID, DCC, SLC> {
    account_provider_client: APC,
    credential_issuer_discovery: CID,
    disclosure_client: DCC,
    crl_verifier: WalletCertificateCrlVerifier,
    status_list_client: SLC,
}

#[derive(Clone, Debug)]
pub(crate) enum WalletCertificateCrlVerifier {
    Http(CertificateCrlVerifier),
    #[cfg(any(test, feature = "test"))]
    Mock(MockCertificateCrlVerifier),
}

#[cfg(any(test, feature = "test"))]
impl WalletClients<MockAccountProviderClient, MockIssuanceDiscovery, MockDisclosureClient, MockStatusListClient> {
    pub fn new_mock(crl_verifier: MockCertificateCrlVerifier) -> Self {
        Self {
            account_provider_client: MockAccountProviderClient::default(),
            credential_issuer_discovery: MockIssuanceDiscovery::default(),
            disclosure_client: MockDisclosureClient::default(),
            crl_verifier: WalletCertificateCrlVerifier::Mock(crl_verifier),
            status_list_client: MockStatusListClient::default(),
        }
    }
}

#[cfg(feature = "test")]
impl<APC, C>
    WalletClients<
        APC,
        HttpIssuanceDiscovery<MockCrlFetcher, C>,
        VpDisclosureClient<HttpVpMessageClient, MockCrlFetcher, C>,
        HttpStatusListClient,
    >
where
    APC: Default,
    C: StatusListClient + Clone,
{
    pub fn new_with_mock_crl_verifier_and_registration_certificate_status_list_client(
        crl_verifier: MockCertificateCrlVerifier,
        registration_certificate_status_list_client: C,
    ) -> Result<Self, reqwest::Error> {
        let credential_issuer_discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(reqwest_client_builder())?,
            crl_verifier.clone(),
            registration_certificate_status_list_client.clone(),
        );
        let status_list_client = HttpStatusListClient::new(default_reqwest_client_builder())?;
        let disclosure_client = VpDisclosureClient::new(
            HttpVpMessageClient::new(HttpClient::try_new(reqwest_client_builder())?),
            crl_verifier.clone(),
            registration_certificate_status_list_client,
        );

        Ok(Self {
            account_provider_client: APC::default(),
            credential_issuer_discovery,
            disclosure_client,
            crl_verifier: WalletCertificateCrlVerifier::Mock(crl_verifier),
            status_list_client,
        })
    }
}

fn reqwest_client_builder() -> ClientBuilder {
    cfg_select! {
        feature = "allow_insecure_url" => default_reqwest_client_builder(),
        _ => http_utils::reqwest::default_tls_reqwest_client_builder(),
    }
}

impl<APC> WalletClients<APC, HttpIssuanceDiscovery, VpDisclosureClient, HttpStatusListClient>
where
    APC: Default,
{
    pub fn new() -> Result<Self, reqwest::Error> {
        // Note that HTTP is explicitly allowed for CRL distribution points. CRL integrity and issuer authenticity are
        // established by the CRL signature during certificate-chain verification.
        let crl_verifier = CertificateCrlVerifier::new_with_default_cache(default_reqwest_client_builder().build()?);
        // Note that HTTP is explicitly allowed for the retrieval of status lists.
        let status_list_client = HttpStatusListClient::new(default_reqwest_client_builder())?;
        let credential_issuer_discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(reqwest_client_builder())?,
            crl_verifier.clone(),
            status_list_client.clone(),
        );
        let disclosure_client = VpDisclosureClient::new(
            HttpVpMessageClient::new(HttpClient::try_new(reqwest_client_builder())?),
            crl_verifier.clone(),
            status_list_client.clone(),
        );

        let clients = Self {
            account_provider_client: APC::default(),
            credential_issuer_discovery,
            disclosure_client,
            crl_verifier: WalletCertificateCrlVerifier::Http(crl_verifier),
            status_list_client,
        };

        Ok(clients)
    }
}

impl<CR, UR, S, AKH, APC, CID, DCC, CPC, SLC> Wallet<CR, UR, S, AKH, APC, CID, DCC, CPC, SLC>
where
    AKH: AttestedKeyHolder,
    CID: IssuanceDiscovery,
    DCC: DisclosureClient,
    SLC: StatusListClient,
{
    pub(super) fn new(
        storage: S,
        key_holder: AKH,
        repositories: WalletRepositories<CR, UR>,
        wallet_clients: WalletClients<APC, CID, DCC, SLC>,
        registration_status: RegistrationStatus,
        session: Option<Session<CID::Authorization, CID::Issuance, DCC::Session>>,
    ) -> Self {
        let registration = match registration_status {
            RegistrationStatus::Unregistered => WalletRegistration::Unregistered,
            RegistrationStatus::KeyIdentifierGenerated(key_identifier) => {
                WalletRegistration::KeyIdentifierGenerated(key_identifier)
            }
            RegistrationStatus::Registered(data) => {
                // If the database contains a registration, an attested key
                // already exists and we can reference it by its identifier.
                // If a reference to this key already exists within the process
                // this is programmer error and should result in a panic.
                let attested_key = key_holder
                    .attested_key(data.attested_key_identifier.clone())
                    .expect("should be able to instantiate hardware attested key");

                WalletRegistration::Registered {
                    attested_key: Arc::new(attested_key),
                    data,
                }
            }
        };

        Wallet {
            config_repository: Arc::new(repositories.config_repository),
            update_policy_repository: repositories.update_policy_repository,
            storage: Arc::new(RwLock::new(storage)),
            key_holder,
            registration,
            account_provider_client: Arc::new(wallet_clients.account_provider_client),
            issuance_discovery: wallet_clients.credential_issuer_discovery,
            disclosure_client: wallet_clients.disclosure_client,
            close_proximity_disclosure: PhantomData,
            crl_verifier: wallet_clients.crl_verifier,
            status_list_client: Arc::new(wallet_clients.status_list_client),
            session,
            lock: WalletLock::new(true),
            attestations_callback: Arc::default(),
            recent_history_callback: None,
            scheduled_notifications_callback: Arc::default(),
            direct_notifications_callback: Arc::default(),
            revocation_status_job_handle: None,
        }
    }

    /// Initialize the wallet by loading initial state.
    pub async fn init_registration(
        mut storage: S,
        key_holder: AKH,
        repositories: WalletRepositories<CR, UR>,
        wallet_clients: WalletClients<APC, CID, DCC, SLC>,
    ) -> Result<Self, WalletInitError>
    where
        CR: Repository<Arc<WalletConfiguration>> + Send + Sync + 'static,
        UR: BackgroundUpdateableRepository<VersionState, TlsPinningConfig>,
        SLC: Sync + 'static,
        S: Storage + Sync + 'static,
    {
        let http_config = repositories
            .config_repository
            .get()
            .update_policy_server
            .http_config
            .clone();
        repositories.update_policy_repository.fetch_in_background(http_config);

        let registration_status = Self::fetch_registration_status(&mut storage).await?;
        let restored_session = if matches!(registration_status, RegistrationStatus::Registered(_)) {
            Self::fetch_persisted_session(&storage, &wallet_clients.credential_issuer_discovery).await?
        } else {
            None
        };

        let mut wallet = Self::new(
            storage,
            key_holder,
            repositories,
            wallet_clients,
            registration_status,
            restored_session,
        );

        wallet.start_background_revocation_checks(REVOCATION_CHECK_FREQUENCY);

        Ok(wallet)
    }
}

impl<CR, UR, S, AKH, APC, CID, DCC, CPC, SLC> Wallet<CR, UR, S, AKH, APC, CID, DCC, CPC, SLC>
where
    S: Storage,
    AKH: AttestedKeyHolder,
    CID: IssuanceDiscovery,
    DCC: DisclosureClient,
    SLC: StatusListClient,
{
    /// Attempts to fetch the initial data from storage, without creating a database if there is none.
    async fn fetch_registration_status(storage: &mut S) -> Result<RegistrationStatus, StorageError> {
        match storage.state().await? {
            // If there is no database file, we can conclude early that there is no registration.
            StorageState::Uninitialized => return Ok(RegistrationStatus::Unregistered),
            // Open the database, if necessary.
            StorageState::Unopened => match storage.open().await {
                Err(StorageError::KeyFile(KeyFileError::Encryption(error)))
                    if matches!(
                        error.downcast_ref(),
                        Some(HardwareKeyStoreError::KeyStoreError(KeyStoreError::DeviceLocked))
                    ) =>
                {
                    // Startup can race the OS making protected keys available during unlock.
                    tokio::time::sleep(DEVICE_UNLOCK_RETRY_DELAY).await;
                    storage.open().await?;
                }
                result => result?,
            },
            StorageState::Opened => (),
        }

        let (key_data, registration_data) = try_join!(
            storage.fetch_data::<KeyData>(),
            storage.fetch_data::<RegistrationData>()
        )?;

        let registration_status = match (key_data, registration_data) {
            (None, None) => RegistrationStatus::Unregistered,
            (Some(key_data), None) => RegistrationStatus::KeyIdentifierGenerated(key_data.identifier),
            (_, Some(registration_data)) => RegistrationStatus::Registered(registration_data),
        };

        Ok(registration_status)
    }

    async fn fetch_persisted_session(
        storage: &S,
        issuance_discovery: &CID,
    ) -> Result<Option<Session<CID::Authorization, CID::Issuance, DCC::Session>>, WalletInitError> {
        let issuance_session_data = storage
            .fetch_data::<PersistedIssuanceSessionData<<CID::Authorization as AuthorizationSession>::Persisted>>()
            .await?;
        let pin_recovery_session_data = storage
            .fetch_data::<PersistedPinRecoverySessionData<<CID::Authorization as AuthorizationSession>::Persisted>>()
            .await?;

        match (issuance_session_data, pin_recovery_session_data) {
            (Some(_), Some(_)) => Err(WalletInitError::ConflictingPersistedSessions),
            (Some(data), None) => {
                let authorization_session =
                    issuance_discovery.restore_authorization_session(data.authorization_session);
                let issuance_session = WalletIssuanceSession::new(
                    data.purpose,
                    SessionState::AuthorizationStarted { authorization_session },
                );
                Ok(Some(Session::Issuance(issuance_session)))
            }
            (None, Some(data)) => {
                let authorization_session =
                    issuance_discovery.restore_authorization_session(data.authorization_session);

                Ok(Some(Session::PinRecovery(PinRecoverySession::OAuth {
                    authorization_session,
                })))
            }
            (None, None) => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use http_utils::urls;
    use openid4vc::disclosure_session::mock::MockDisclosureClient;
    use openid4vc::wallet_issuance::mock::MockAuthorizationSession;
    use openid4vc::wallet_issuance::mock::MockAuthorizationSessionData;
    use openid4vc::wallet_issuance::mock::MockIssuanceDiscovery;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::Generate;
    use token_status_list::verification::client::mock::MockStatusListClient;
    use wallet_account::RevocationCode;

    use super::super::test;
    use super::super::test::WalletDeviceVendor;
    use super::*;
    use crate::PidIssuancePurpose;
    use crate::account_provider::MockAccountProviderClient;
    use crate::config::LocalConfigurationRepository;
    use crate::config::UNIVERSAL_LINK_BASE_URL;
    use crate::pin::key as pin_key;
    use crate::storage::MockStorage;
    use crate::update_policy::MockUpdatePolicyRepository;
    use crate::wallet::PersistedIssuanceSessionData;
    use crate::wallet::PersistedPinRecoverySessionData;
    use crate::wallet::UriType;
    use crate::wallet::test::TestWalletMockStorage;
    use crate::wallet::test::generate_key_holder;
    use crate::wallet::uri::RedirectUri;

    // Tests if the `Wallet::init_registration()` method completes successfully with the mock generics.
    #[tokio::test]
    async fn test_wallet_init_registration() {
        let wallet = TestWalletMockStorage::new_init_registration(WalletDeviceVendor::Apple)
            .await
            .expect("Could not initialize wallet");

        assert!(!wallet.has_registration());
    }

    // Tests the initialization logic on a wallet without a database file.
    #[tokio::test]
    async fn test_wallet_init_fetch_registration_unopened_database() {
        let mut storage = MockStorage::default();
        storage.expect_state().returning(|| Ok(StorageState::Uninitialized));

        let wallet = TestWalletMockStorage::new_init_registration_with_mock_storage(
            generate_key_holder(WalletDeviceVendor::Apple),
            storage,
        )
        .await
        .expect("Could not initialize wallet");

        // The wallet should have no registration, and no database should be opened.
        assert!(!wallet.registration.is_registered());
        assert!(!wallet.has_registration());
        assert!(matches!(
            wallet.storage.read().await.state().await.unwrap(),
            StorageState::Uninitialized
        ));

        // The wallet should be locked by default
        assert!(wallet.is_locked());
    }

    fn locked_storage_error() -> StorageError {
        KeyFileError::Encryption(HardwareKeyStoreError::from(KeyStoreError::DeviceLocked).into()).into()
    }

    #[tokio::test]
    async fn test_wallet_init_opens_storage_after_unlock() {
        let mut storage = MockStorage::default();
        storage.expect_state().times(1).returning(|| Ok(StorageState::Unopened));
        storage.expect_open().once().return_once(|| Err(locked_storage_error()));
        storage.expect_open().once().return_once(|| Ok(()));
        storage.expect_fetch_data::<RegistrationData>().returning(|| Ok(None));
        storage.expect_fetch_data::<KeyData>().returning(|| Ok(None));
        storage.expect_state().times(1).returning(|| Ok(StorageState::Opened));

        let wallet = TestWalletMockStorage::new_init_registration_with_mock_storage(
            generate_key_holder(WalletDeviceVendor::Apple),
            storage,
        )
        .await
        .expect("Could not initialize wallet");
        // The wallet should have no registration, the database should be opened.
        assert!(!wallet.registration.is_registered());
        assert!(!wallet.has_registration());
        assert!(matches!(
            wallet.storage.read().await.state().await.unwrap(),
            StorageState::Opened
        ));
    }

    #[tokio::test]
    async fn test_wallet_init_returns_persistent_lock_after_one_retry() {
        let mut storage = MockStorage::default();
        storage.expect_state().once().returning(|| Ok(StorageState::Unopened));
        storage.expect_open().times(2).returning(|| Err(locked_storage_error()));

        assert_matches!(
            TestWalletMockStorage::<LocalConfigurationRepository>::fetch_registration_status(&mut storage).await.err(),
            Some(StorageError::KeyFile(KeyFileError::Encryption(error)))
                if matches!(error.downcast_ref(), Some(HardwareKeyStoreError::KeyStoreError(KeyStoreError::DeviceLocked)))
        );
    }

    #[tokio::test]
    async fn test_wallet_init_returns_other_keystore_errors_immediately() {
        let mut storage = MockStorage::default();
        storage.expect_state().once().returning(|| Ok(StorageState::Unopened));
        storage.expect_open().once().return_once(|| {
            let error = KeyStoreError::KeyError {
                reason: "other failure".to_owned(),
            };
            Err(KeyFileError::Encryption(HardwareKeyStoreError::from(error).into()).into())
        });

        assert_matches!(
            TestWalletMockStorage::<LocalConfigurationRepository>::fetch_registration_status(&mut storage).await.err(),
            Some(StorageError::KeyFile(KeyFileError::Encryption(error)))
                if matches!(error.downcast_ref(), Some(HardwareKeyStoreError::KeyStoreError(KeyStoreError::KeyError { .. })))
        );
    }

    // Tests the initialization logic on a wallet with a database file that contains a registration.
    #[tokio::test]
    async fn test_wallet_init_fetch_with_registration() {
        let key_holder = test::generate_key_holder(WalletDeviceVendor::Apple);
        key_holder.populate_key_identifier("key_id_123".to_string(), SigningKey::generate());

        let pin_salt = pin_key::new_pin_salt();
        let expected_pin_salt = pin_salt.clone();

        let mut storage = MockStorage::default();
        storage.expect_state().times(1).returning(|| Ok(StorageState::Unopened));
        storage.expect_open().returning(|| Ok(()));
        storage.expect_fetch_data::<RegistrationData>().returning(move || {
            Ok(Some(RegistrationData {
                attested_key_identifier: "key_id_123".to_string(),
                pin_salt: expected_pin_salt.clone(),
                wallet_id: "wallet_123".to_string(),
                wallet_certificate: "this.isa.jwt".parse().unwrap(),
                revocation_code: RevocationCode::new_random(),
            }))
        });
        storage.expect_fetch_data::<KeyData>().returning(|| Ok(None));
        storage
            .expect_fetch_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .returning(|| Ok(None));
        storage
            .expect_fetch_data::<PersistedPinRecoverySessionData<MockAuthorizationSessionData>>()
            .returning(|| Ok(None));
        storage.expect_state().times(1).returning(|| Ok(StorageState::Opened));

        let wallet = TestWalletMockStorage::new_init_registration_with_mock_storage(key_holder, storage)
            .await
            .expect("Could not initialize wallet");

        // The wallet should have a registration, the database should be opened.
        assert!(wallet.registration.is_registered());
        assert!(wallet.has_registration());
        assert!(matches!(
            wallet.storage.read().await.state().await.unwrap(),
            StorageState::Opened
        ));

        // The registration data should now be available.
        let (_, registration_data) = wallet.registration.as_key_and_registration_data().unwrap();
        assert_eq!(registration_data.pin_salt.as_ref(), pin_salt.as_ref());
    }

    #[tokio::test]
    async fn test_wallet_init_restores_issuance_oauth_session() {
        let key_holder = test::generate_key_holder(WalletDeviceVendor::Apple);
        key_holder.populate_key_identifier("key_id_123".to_string(), SigningKey::generate());

        let mut storage = MockStorage::default();
        storage.expect_state().times(1).returning(|| Ok(StorageState::Unopened));
        storage.expect_open().returning(|| Ok(()));
        storage.expect_fetch_data::<RegistrationData>().returning(|| {
            Ok(Some(RegistrationData {
                attested_key_identifier: "key_id_123".to_string(),
                pin_salt: pin_key::new_pin_salt(),
                wallet_id: "wallet_123".to_string(),
                wallet_certificate: "this.isa.jwt".parse().unwrap(),
                revocation_code: RevocationCode::new_random(),
            }))
        });
        storage.expect_fetch_data::<KeyData>().returning(|| Ok(None));
        storage
            .expect_fetch_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .returning(|| {
                Ok(Some(PersistedIssuanceSessionData {
                    purpose: Some(PidIssuancePurpose::Enrollment),
                    authorization_session: MockAuthorizationSessionData {
                        auth_url: "https://example.com/auth".parse().unwrap(),
                        state: "state".to_string(),
                    },
                }))
            });
        storage
            .expect_fetch_data::<PersistedPinRecoverySessionData<MockAuthorizationSessionData>>()
            .returning(|| Ok(None));
        storage.expect_state().times(1).returning(|| Ok(StorageState::Opened));

        let mut discovery = MockIssuanceDiscovery::default();
        discovery
            .expect_restore_authorization_session_sync()
            .return_once(|data| {
                let mut session = MockAuthorizationSession::new();
                session.expect_get_auth_url().return_const(data.auth_url);
                session.expect_get_state().return_const(data.state);
                session
            });

        let config_server_config = default_config_server_config();
        let config_repository =
            UpdatingConfigurationRepository::new(LocalConfigurationRepository::default(), config_server_config.into())
                .await;
        let mut wallet_clients: WalletClients<
            MockAccountProviderClient,
            MockIssuanceDiscovery,
            MockDisclosureClient,
            MockStatusListClient,
        > = WalletClients::new_mock(MockCertificateCrlVerifier::new_for_ca(&test::WRPAC_CA));
        wallet_clients.credential_issuer_discovery = discovery;

        let wallet: TestWalletMockStorage = Wallet::init_registration(
            storage,
            key_holder,
            WalletRepositories {
                config_repository,
                update_policy_repository: MockUpdatePolicyRepository::default(),
            },
            wallet_clients,
        )
        .await
        .unwrap();

        assert_matches!(
            &wallet.session,
            Some(Session::Issuance(WalletIssuanceSession::Pid {
                purpose: PidIssuancePurpose::Enrollment,
                ..
            }))
        );
        assert_matches!(
            wallet
                .identify_uri(urls::issuance_base_uri(&UNIVERSAL_LINK_BASE_URL).as_ref().as_str())
                .unwrap(),
            UriType::Redirect(RedirectUri::PidIssuance)
        );
    }

    #[tokio::test]
    async fn test_wallet_init_restores_pin_recovery_oauth_session() {
        let key_holder = test::generate_key_holder(WalletDeviceVendor::Apple);
        key_holder.populate_key_identifier("key_id_123".to_string(), SigningKey::generate());

        let mut storage = MockStorage::default();
        storage.expect_state().times(1).returning(|| Ok(StorageState::Unopened));
        storage.expect_open().returning(|| Ok(()));
        storage.expect_fetch_data::<RegistrationData>().returning(|| {
            Ok(Some(RegistrationData {
                attested_key_identifier: "key_id_123".to_string(),
                pin_salt: pin_key::new_pin_salt(),
                wallet_id: "wallet_123".to_string(),
                wallet_certificate: "this.isa.jwt".parse().unwrap(),
                revocation_code: RevocationCode::new_random(),
            }))
        });
        storage.expect_fetch_data::<KeyData>().returning(|| Ok(None));
        storage
            .expect_fetch_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .returning(|| Ok(None));
        storage
            .expect_fetch_data::<PersistedPinRecoverySessionData<MockAuthorizationSessionData>>()
            .returning(|| {
                Ok(Some(PersistedPinRecoverySessionData {
                    authorization_session: MockAuthorizationSessionData {
                        auth_url: "https://example.com/auth".parse().unwrap(),
                        state: "state".to_string(),
                    },
                }))
            });
        storage.expect_state().times(1).returning(|| Ok(StorageState::Opened));

        let mut discovery = MockIssuanceDiscovery::default();
        discovery
            .expect_restore_authorization_session_sync()
            .return_once(|data| {
                let mut session = MockAuthorizationSession::new();
                session.expect_get_auth_url().return_const(data.auth_url);
                session.expect_get_state().return_const(data.state);
                session
            });

        let config_server_config = default_config_server_config();
        let config_repository =
            UpdatingConfigurationRepository::new(LocalConfigurationRepository::default(), config_server_config.into())
                .await;
        let mut wallet_clients: WalletClients<
            MockAccountProviderClient,
            MockIssuanceDiscovery,
            MockDisclosureClient,
            MockStatusListClient,
        > = WalletClients::new_mock(MockCertificateCrlVerifier::new_for_ca(&test::WRPAC_CA));
        wallet_clients.credential_issuer_discovery = discovery;

        let wallet: TestWalletMockStorage = Wallet::init_registration(
            storage,
            key_holder,
            WalletRepositories {
                config_repository,
                update_policy_repository: MockUpdatePolicyRepository::default(),
            },
            wallet_clients,
        )
        .await
        .unwrap();

        assert_matches!(
            &wallet.session,
            Some(Session::PinRecovery(PinRecoverySession::OAuth { .. }))
        );
        assert_matches!(
            wallet
                .identify_uri(urls::issuance_base_uri(&UNIVERSAL_LINK_BASE_URL).as_ref().as_str())
                .unwrap(),
            UriType::Redirect(RedirectUri::PinRecovery)
        );
    }

    #[tokio::test]
    async fn test_wallet_init_errors_on_conflicting_persisted_sessions() {
        let key_holder = test::generate_key_holder(WalletDeviceVendor::Apple);
        key_holder.populate_key_identifier("key_id_123".to_string(), SigningKey::generate());

        let mut storage = MockStorage::default();
        storage.expect_state().times(1).returning(|| Ok(StorageState::Unopened));
        storage.expect_open().returning(|| Ok(()));
        storage.expect_fetch_data::<RegistrationData>().returning(|| {
            Ok(Some(RegistrationData {
                attested_key_identifier: "key_id_123".to_string(),
                pin_salt: pin_key::new_pin_salt(),
                wallet_id: "wallet_123".to_string(),
                wallet_certificate: "this.isa.jwt".parse().unwrap(),
                revocation_code: RevocationCode::new_random(),
            }))
        });
        storage.expect_fetch_data::<KeyData>().returning(|| Ok(None));
        storage
            .expect_fetch_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .returning(|| {
                Ok(Some(PersistedIssuanceSessionData {
                    purpose: Some(PidIssuancePurpose::Enrollment),
                    authorization_session: MockAuthorizationSessionData {
                        auth_url: "https://example.com/auth".parse().unwrap(),
                        state: "issuance_state".to_string(),
                    },
                }))
            });
        storage
            .expect_fetch_data::<PersistedPinRecoverySessionData<MockAuthorizationSessionData>>()
            .returning(|| {
                Ok(Some(PersistedPinRecoverySessionData {
                    authorization_session: MockAuthorizationSessionData {
                        auth_url: "https://example.com/auth".parse().unwrap(),
                        state: "pin_recovery_state".to_string(),
                    },
                }))
            });

        let config_server_config = default_config_server_config();
        let config_repository =
            UpdatingConfigurationRepository::new(LocalConfigurationRepository::default(), config_server_config.into())
                .await;
        let wallet_clients: WalletClients<
            MockAccountProviderClient,
            MockIssuanceDiscovery,
            MockDisclosureClient,
            MockStatusListClient,
        > = WalletClients::new_mock(MockCertificateCrlVerifier::new_for_ca(&test::WRPAC_CA));

        let result: Result<TestWalletMockStorage, WalletInitError> = Wallet::init_registration(
            storage,
            key_holder,
            WalletRepositories {
                config_repository,
                update_policy_repository: MockUpdatePolicyRepository::default(),
            },
            wallet_clients,
        )
        .await;

        let error = match result {
            Ok(_) => panic!("wallet init should fail when both persisted sessions are present"),
            Err(error) => error,
        };

        assert_matches!(error, WalletInitError::ConflictingPersistedSessions);
    }

    #[tokio::test]
    #[should_panic]
    async fn test_wallet_init_fetch_with_registration_panic() {
        let mut storage = MockStorage::default();
        storage.expect_state().returning(|| Ok(StorageState::Unopened));

        let _ = TestWalletMockStorage::new_init_registration_with_mock_storage(
            generate_key_holder(WalletDeviceVendor::Apple),
            storage,
        )
        .await;
    }
}
