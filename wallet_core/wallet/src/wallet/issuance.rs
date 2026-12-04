use std::collections::BTreeMap;
use std::collections::HashSet;
use std::num::NonZeroU8;
use std::sync::Arc;

use attestation_data::credential_payload::CredentialContents;
use attestation_data::organization::Organization;
use attestation_types::credential_format::Format;
use attestation_types::credential_kind::CredentialKind;
use attestation_types::credential_kind::CredentialKindRef;
use chrono::DateTime;
use chrono::Utc;
use crypto::x509::CertificateParseError;
use derive_more::IsVariant;
use error_category::ErrorCategory;
use error_category::sentry_capture_error;
use http_utils::client::TlsPinningConfig;
use http_utils::urls;
use itertools::Either;
use itertools::Itertools;
use jwt::error::JwtVerifyError;
use language_tags::LanguageTag;
use openid4vc::disclosure_session::DisclosureClient;
use openid4vc::wallet_issuance::AuthorizationSession;
use openid4vc::wallet_issuance::CredentialSelection;
use openid4vc::wallet_issuance::IssuanceDiscovery;
use openid4vc::wallet_issuance::IssuanceDiscoveryParameters;
use openid4vc::wallet_issuance::IssuanceFlow;
use openid4vc::wallet_issuance::IssuanceSession;
use openid4vc::wallet_issuance::OfferedCredentialPreview;
use openid4vc::wallet_issuance::WalletIssuanceError;
use openid4vc::wallet_issuance::authorization::OAuthError;
use openid4vc::wallet_issuance::credential::CredentialWithMetadata;
use p256::ecdsa::signature;
use platform_support::attested_key::AppleAttestedKey;
use platform_support::attested_key::AttestedKeyHolder;
use platform_support::attested_key::GoogleAttestedKey;
use serde::Deserialize;
use serde::Serialize;
use tracing::info;
use tracing::instrument;
use update_policy_model::update_policy::VersionState;
use url::Url;
use utils::built_info::version;
use utils::generator::Generator;
use utils::generator::TimeGenerator;
use utils::vec_at_least::IntoNonEmptyIterator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use uuid::Uuid;
use wallet_account::NL_WALLET_CLIENT_ID;
use wallet_account::messages::instructions::DiscloseRecoveryCode;
use wallet_configuration::wallet_config::PidAttributesConfiguration;
use wallet_configuration::wallet_config::WalletConfiguration;

use super::PersistedIssuanceSessionData;
use super::Wallet;
use crate::account_provider::AccountProviderClient;
use crate::attestation::AttestationError;
use crate::attestation::AttestationIdentity;
use crate::attestation::AttestationPresentation;
use crate::config::UNIVERSAL_LINK_BASE_URL;
use crate::errors::ChangePinError;
use crate::errors::HistoryError;
use crate::errors::UpdatePolicyError;
use crate::instruction::InstructionClient;
use crate::instruction::InstructionError;
use crate::instruction::RemoteEcdsaKeyError;
use crate::instruction::RemoteEcdsaWscd;
use crate::pin::key::Pin;
use crate::repository::Repository;
use crate::repository::UpdateableRepository;
use crate::storage::Storage;
use crate::storage::StorageError;
use crate::storage::StoredAttestationCopy;
use crate::storage::TransferData;
use crate::transfer::TransferSessionId;
use crate::wallet::Session;
use crate::wallet::attestations::AttestationsError;
use crate::wallet::notifications::NotificationsError;
use crate::wallet::recovery_code::CheckedRecoveryCodeDisclosure;
use crate::wallet::recovery_code::RecoveryCodeError;
use crate::wallet::state::AttestedKeyRegistrationDataAndConfig;
use crate::wallet::state::CheckPreconditionsError;

#[derive(Debug, thiserror::Error, ErrorCategory)]
#[category(defer)]
pub enum IssuanceError {
    #[error("preconditions failed: {0}")]
    #[category(expected)]
    CheckPreconditions(#[from] CheckPreconditionsError),

    #[error("issuance session is not in the correct state")]
    #[category(expected)]
    SessionState,

    #[error("PID already present")]
    #[category(critical)]
    PidAlreadyPresent,

    #[error("cannot renew PID: wallet has no PID")]
    #[category(critical)]
    NoPidPresent,

    #[error("user denied authentication")]
    #[category(expected)]
    AuthorizationDenied,

    #[error("could not retrieve attestations from issuer: {0}")]
    IssuanceSession(#[from] WalletIssuanceError),

    #[error("could not retrieve attestations from issuer: {error}")]
    IssuerServer {
        organization: Box<Organization>,
        #[defer]
        #[source]
        error: WalletIssuanceError,
    },

    #[error("error sending instruction to Wallet Provider: {0}")]
    Instruction(#[from] InstructionError),

    #[error("invalid signature received from Wallet Provider: {0}")]
    #[category(critical)]
    Signature(#[from] signature::Error),

    #[error("no signature received from Wallet Provider")]
    #[category(critical)]
    MissingSignature,

    #[error("could not insert attestations in database: {0}")]
    AttestationStorage(#[source] StorageError),

    #[error("could not query attestations in database: {0}")]
    AttestationQuery(#[source] StorageError),

    #[error("could not update issuance OAuth session state in database: {0}")]
    SessionStorage(#[source] StorageError),

    #[error("key '{0}' not found in Wallet Provider")]
    #[category(pd)]
    KeyNotFound(String),

    #[error("error emitting attestations: {0}")]
    Attestations(#[from] AttestationsError),

    #[error("error emitting notifications: {0}")]
    Notifications(#[from] NotificationsError),

    #[error("error emtting history event: {0}")]
    Events(#[from] HistoryError),

    #[error("error finalizing pin change: {0}")]
    ChangePin(#[from] ChangePinError),

    #[error("JWT credential error: {0}")]
    JwtCredential(#[from] JwtVerifyError),

    #[error("error converting credential payload to attestation: {error}")]
    #[category(critical)]
    Attestation {
        organization: Box<Organization>,
        #[source]
        error: AttestationError,
    },

    #[error("certificate error: {0}")]
    Certificate(#[from] CertificateParseError),

    #[error("error storing transfer data in database: {0}")]
    TransferDataStorage(#[source] StorageError),

    #[error("recovery code error: {0}")]
    RecoveryCode(#[from] RecoveryCodeError),
}

#[derive(Debug)]
pub enum WalletIssuanceSession<AS, IS> {
    Pid {
        purpose: PidIssuancePurpose,
        session_state: SessionState<AS, IS>,
    },
    Generic {
        session_state: SessionState<AS, IS>,
    },
    /// A PID has been received for review, but not yet committed.
    PidReceived {
        purpose: PidIssuancePurpose,
        credentials: VecNonEmpty<(CredentialWithMetadata, AttestationPresentation)>,
        recovery_code_disclosure: CheckedRecoveryCodeDisclosure,
    },
    /// Credentials have been received for review, but not yet committed.
    GenericReceived {
        credentials: VecNonEmpty<(CredentialWithMetadata, AttestationPresentation)>,
    },
}

#[derive(Debug, IsVariant)]
pub enum SessionState<AS, IS> {
    AuthorizationStarted {
        authorization_session: AS,
    },
    IssuanceAuthorized {
        preview_attestations: Option<VecNonEmpty<AttestationPresentation>>,
        protocol_state: IS,
    },
}

impl<AS, IS> WalletIssuanceSession<AS, IS> {
    pub fn new(pid_purpose: Option<PidIssuancePurpose>, session_state: SessionState<AS, IS>) -> Self {
        match pid_purpose {
            Some(purpose) => WalletIssuanceSession::Pid { purpose, session_state },
            None => WalletIssuanceSession::Generic { session_state },
        }
    }

    pub fn pid_purpose(&self) -> Option<PidIssuancePurpose> {
        match self {
            WalletIssuanceSession::Pid { purpose, .. } | WalletIssuanceSession::PidReceived { purpose, .. } => {
                Some(*purpose)
            }
            WalletIssuanceSession::Generic { .. } | WalletIssuanceSession::GenericReceived { .. } => None,
        }
    }

    /// Returns the state of the issuance protocol, or `None` if the credentials have already been received.
    pub fn session_state(&self) -> Option<&SessionState<AS, IS>> {
        match self {
            WalletIssuanceSession::Pid { session_state, .. } | WalletIssuanceSession::Generic { session_state } => {
                Some(session_state)
            }
            WalletIssuanceSession::PidReceived { .. } | WalletIssuanceSession::GenericReceived { .. } => None,
        }
    }

    fn session_state_mut(&mut self) -> Option<&mut SessionState<AS, IS>> {
        match self {
            WalletIssuanceSession::Pid { session_state, .. } | WalletIssuanceSession::Generic { session_state } => {
                Some(session_state)
            }
            WalletIssuanceSession::PidReceived { .. } | WalletIssuanceSession::GenericReceived { .. } => None,
        }
    }

    fn into_session_state(self) -> Option<SessionState<AS, IS>> {
        match self {
            WalletIssuanceSession::Pid { session_state, .. } | WalletIssuanceSession::Generic { session_state } => {
                Some(session_state)
            }
            WalletIssuanceSession::PidReceived { .. } | WalletIssuanceSession::GenericReceived { .. } => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct IssuanceResult {
    pub transfer_session_id: Option<TransferSessionId>,
}

#[derive(Debug)]
pub enum IssuanceStartResult {
    AuthorizationUrl(Url),
    Previews(VecNonEmpty<AttestationPresentation>),
    NoPreviews { issuer: Box<Organization> },
}

#[derive(Debug)]
pub enum IssuanceContinueResult {
    Previews(VecNonEmpty<AttestationPresentation>),
    NoPreviews { issuer: Box<Organization> },
}

impl From<IssuanceContinueResult> for IssuanceStartResult {
    fn from(value: IssuanceContinueResult) -> Self {
        match value {
            IssuanceContinueResult::Previews(attestations) => Self::Previews(attestations),
            IssuanceContinueResult::NoPreviews { issuer } => Self::NoPreviews { issuer },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PidIssuancePurpose {
    Enrollment,
    Renewal,
}

#[derive(Debug, Clone, Copy)]
pub enum PidAttestationFormat {
    SdJwt,
    Either,
}

/// Whether an issuance session has credential previews.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreviewMode {
    WithPreviews,
    WithoutPreviews,
}

/// The credentials received by [`Wallet::receive_credentials`], containing everything needed to process and store them.
struct ReceivedCredentials<IC> {
    credentials: VecNonEmpty<CredentialWithMetadata>,
    preview_attestations: Option<VecNonEmpty<AttestationPresentation>>,
    organization: Organization,
    pid_purpose: Option<PidIssuancePurpose>,
    instruction_client: IC,
}

impl<CR, UR, S, AKH, APC, CID, DCC, CPC, SLC> Wallet<CR, UR, S, AKH, APC, CID, DCC, CPC, SLC>
where
    S: Storage,
    AKH: AttestedKeyHolder,
    CID: IssuanceDiscovery,
    DCC: DisclosureClient,
{
    pub(super) async fn has_pid(
        &self,
        config: &PidAttributesConfiguration,
        format: PidAttestationFormat,
    ) -> Result<bool, StorageError> {
        let pid_credential_kinds = match format {
            PidAttestationFormat::Either => Either::Left(config.credential_kinds()),
            PidAttestationFormat::SdJwt => Either::Right(config.sd_jwt_credential_kinds()),
        };

        self.storage
            .read()
            .await
            .has_any_attestations_with_credential_kinds(
                pid_credential_kinds.map(CredentialKindRef::into_owned).collect(),
            )
            .await
    }
}

impl<CR, UR, S, AKH, APC, CID, DCC, CPC, SLC> Wallet<CR, UR, S, AKH, APC, CID, DCC, CPC, SLC>
where
    CR: Repository<Arc<WalletConfiguration>>,
    UR: Repository<VersionState>,
    S: Storage,
    AKH: AttestedKeyHolder,
    CID: IssuanceDiscovery,
    DCC: DisclosureClient,
    APC: AccountProviderClient,
{
    #[instrument(skip_all)]
    #[sentry_capture_error]
    pub async fn create_pid_issuance_auth_url(&mut self, purpose: PidIssuancePurpose) -> Result<Url, IssuanceError>
    where
        UR: UpdateableRepository<VersionState, TlsPinningConfig, Error = UpdatePolicyError>,
    {
        info!("Generating OAuth URL, starting issuer discovery");

        self.check_session_preconditions()?;

        info!("Checking if there is an active session");
        if self.session.is_some() {
            return Err(IssuanceError::SessionState);
        }

        info!("Checking if a pid is already present");

        let has_pid = self
            .has_pid(
                &self.config_repository.get().pid_attributes,
                PidAttestationFormat::Either,
            )
            .await
            .map_err(IssuanceError::AttestationQuery)?;

        if purpose == PidIssuancePurpose::Enrollment && has_pid {
            return Err(IssuanceError::PidAlreadyPresent);
        }
        if purpose == PidIssuancePurpose::Renewal && !has_pid {
            return Err(IssuanceError::NoPidPresent);
        }

        let config = self.config_repository.get();
        let (attested_key, registration_data) = self
            .registration
            .as_key_and_registration_data()
            .ok_or_else(|| IssuanceError::CheckPreconditions(CheckPreconditionsError::NotRegistered))?;

        info!("Fetching issuer metadata to discover authorization server");
        let authorization_session = self
            .issuance_discovery
            .start_authorization_code_flow(
                IssuanceDiscoveryParameters::new(
                    &config.pid_credential_offer,
                    CredentialSelection::All,
                    &self.new_remote_wia_client(Arc::clone(attested_key), registration_data, &config),
                    config.wrpac_trust_anchors(),
                    config.wrprc_trust_anchors(),
                ),
                String::from(NL_WALLET_CLIENT_ID),
                urls::issuance_base_uri(&UNIVERSAL_LINK_BASE_URL).into_inner(),
            )
            .await?;

        info!("OAuth URL generated");
        let auth_url = authorization_session.auth_url().clone();
        self.storage
            .write()
            .await
            .upsert_data(&PersistedIssuanceSessionData {
                purpose: Some(purpose),
                authorization_session: authorization_session.persist(),
            })
            .await
            .map_err(IssuanceError::SessionStorage)?;
        self.session.replace(Session::Issuance(WalletIssuanceSession::Pid {
            purpose,
            session_state: SessionState::AuthorizationStarted { authorization_session },
        }));

        Ok(auth_url)
    }

    #[instrument(skip_all)]
    #[sentry_capture_error]
    pub(super) async fn cancel_issuance(&mut self) -> Result<(), IssuanceError> {
        info!("Issuance cancelled / rejected");

        if !matches!(self.session, Some(Session::Issuance(_))) {
            return Err(IssuanceError::SessionState);
        };

        self.storage
            .write()
            .await
            .delete_data::<PersistedIssuanceSessionData<<CID::Authorization as AuthorizationSession>::Persisted>>()
            .await
            .map_err(IssuanceError::SessionStorage)?;

        self.session = None;

        Ok(())
    }

    #[instrument(skip_all)]
    #[sentry_capture_error]
    pub async fn start_issuance_from_offer(
        &mut self,
        offer_uri: Url,
        ui_language: LanguageTag,
    ) -> Result<IssuanceStartResult, IssuanceError>
    where
        UR: UpdateableRepository<VersionState, TlsPinningConfig, Error = UpdatePolicyError>,
    {
        info!("Starting issuance from credential offer URI");

        self.check_session_preconditions()?;

        if self.session.is_some() {
            return Err(IssuanceError::SessionState);
        }

        let config = self.config_repository.get();
        let redirect_uri = urls::issuance_base_uri(&UNIVERSAL_LINK_BASE_URL).into_inner();
        let (attested_key, registration_data) = self
            .registration
            .as_key_and_registration_data()
            .ok_or_else(|| IssuanceError::CheckPreconditions(CheckPreconditionsError::NotRegistered))?;

        let flow = self
            .issuance_discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_uri,
                    CredentialSelection::All,
                    &self.new_remote_wia_client(Arc::clone(attested_key), registration_data, &config),
                    config.wrpac_trust_anchors(),
                    config.wrprc_trust_anchors(),
                ),
                ui_language,
                String::from(NL_WALLET_CLIENT_ID),
                redirect_uri,
            )
            .await?;

        match flow {
            IssuanceFlow::AuthorizationCode { authorization_session } => {
                let auth_url = authorization_session.auth_url().clone();

                self.storage
                    .write()
                    .await
                    .upsert_data(&PersistedIssuanceSessionData {
                        purpose: None,
                        authorization_session: authorization_session.persist(),
                    })
                    .await
                    .map_err(IssuanceError::SessionStorage)?;

                let session_data = WalletIssuanceSession::Generic {
                    session_state: SessionState::AuthorizationStarted { authorization_session },
                };
                self.session.replace(Session::Issuance(session_data));

                let authorization_url = IssuanceStartResult::AuthorizationUrl(auth_url);
                Ok(authorization_url)
            }
            IssuanceFlow::PreAuthorizedCode { issuance_session } => {
                let result = self.prepare_issuance_acceptance(issuance_session, None).await?;
                Ok(result.into())
            }
        }
    }

    #[instrument(skip_all)]
    #[sentry_capture_error]
    pub async fn continue_issuance(&mut self, redirect_uri: Url) -> Result<IssuanceContinueResult, IssuanceError>
    where
        UR: UpdateableRepository<VersionState, TlsPinningConfig, Error = UpdatePolicyError>,
    {
        info!("Received redirect URI, processing URI and retrieving access token");

        self.check_session_preconditions()?;

        info!("Checking if there is an active issuance session");
        if !matches!(
            &self.session,
            Some(Session::Issuance(issuance_session)) if issuance_session.session_state().is_some_and(SessionState::is_authorization_started)
        ) {
            return Err(IssuanceError::SessionState);
        }

        self.storage
            .write()
            .await
            .delete_data::<PersistedIssuanceSessionData<<CID::Authorization as AuthorizationSession>::Persisted>>()
            .await
            .map_err(IssuanceError::SessionStorage)?;

        // Take ownership of the active session, now that we know that it exists.
        let Some(Session::Issuance(issuance_session)) = self.session.take() else {
            return Err(IssuanceError::SessionState);
        };

        let purpose = issuance_session.pid_purpose();
        let Some(SessionState::AuthorizationStarted { authorization_session }) = issuance_session.into_session_state()
        else {
            return Err(IssuanceError::SessionState);
        };

        let config = self.config_repository.get();
        let (attested_key, registration_data) = self
            .registration
            .as_key_and_registration_data()
            .ok_or_else(|| IssuanceError::CheckPreconditions(CheckPreconditionsError::NotRegistered))?;

        let issuance_session = authorization_session
            .start_issuance(
                &redirect_uri,
                &self.new_remote_wia_client(Arc::clone(attested_key), registration_data, &config),
            )
            .await
            .map_err(|e| match e {
                WalletIssuanceError::OAuth(OAuthError::Denied) => IssuanceError::AuthorizationDenied,
                e => IssuanceError::IssuanceSession(e),
            })?;

        self.prepare_issuance_acceptance(issuance_session, purpose).await
    }

    #[instrument(skip_all)]
    pub(super) async fn prepare_issuance_acceptance(
        &mut self,
        issuance_session: CID::Issuance,
        pid_purpose: Option<PidIssuancePurpose>,
    ) -> Result<IssuanceContinueResult, IssuanceError> {
        let config = self.config_repository.get();

        let preview_attestations = match issuance_session.credential_previews() {
            None => None,
            Some(previews) => {
                let previews = previews.collect();
                let organization = issuance_session.issuer_registration().organization();

                Some(
                    self.process_previews(previews, organization, pid_purpose, &config.pid_attributes)
                        .await?,
                )
            }
        };

        let result = match preview_attestations.clone() {
            Some(attestations) => IssuanceContinueResult::Previews(attestations),
            None => IssuanceContinueResult::NoPreviews {
                issuer: Box::new(issuance_session.issuer_registration().organization().clone()),
            },
        };

        self.session.replace(Session::Issuance(WalletIssuanceSession::new(
            pid_purpose,
            SessionState::IssuanceAuthorized {
                preview_attestations,
                protocol_state: issuance_session,
            },
        )));

        Ok(result)
    }

    /// Accepts an issuance session with previews, which the user has already seen, using the PIN and stores the issued
    /// credentials. A session without previews is accepted with [`Self::issue_credentials_for_review`] instead.
    #[instrument(skip_all)]
    #[sentry_capture_error]
    pub async fn accept_issuance(&mut self, pin: Pin) -> Result<IssuanceResult, IssuanceError>
    where
        UR: UpdateableRepository<VersionState, TlsPinningConfig, Error = UpdatePolicyError>,
    {
        info!("Accepting issuance");

        let (attested_key, registration_data, config) = self.check_instruction_preconditions().await?;

        let ReceivedCredentials {
            credentials,
            preview_attestations,
            organization: _,
            pid_purpose,
            instruction_client,
        } = self
            .receive_credentials(
                pin,
                (attested_key, registration_data, Arc::clone(&config)),
                PreviewMode::WithPreviews,
            )
            .await?;

        let attestation_presentations = match preview_attestations {
            Some(preview_attestations) => preview_attestations,
            None => return Err(IssuanceError::SessionState),
        };

        // The Wallet Provider acts on the disclosed recovery code, so disclose it only after every fallible operation
        // that does not have side effects has run. It does have to precede storing the credentials, as the Wallet
        // Provider only unblocks the keys of the issued PID upon disclosure.
        let transfer_session_id = if pid_purpose.is_some() {
            // Check the recovery code in the issued PID against the one in the stored PID, if any. The issued PID is
            // not stored yet, so on a mismatch the issued credentials can simply be dropped.
            let recovery_code_disclosure = self
                .checked_recovery_code_disclosure(&credentials, &config.pid_attributes)
                .await?;

            self.disclose_recovery_code(recovery_code_disclosure, &instruction_client)
                .await?
                // If we're doing PID renewal as opposed to enrolling, we don't want to transfer.
                .filter(|_| pid_purpose == Some(PidIssuancePurpose::Enrollment))
        } else {
            None
        };

        // The attestations can be paired with the credentials by position, as `IssuanceSession::accept_issuance`
        // returns the credentials in the same order as the previews from which `preview_attestations` were created.
        self.store_issued_credentials(
            credentials.into_iter().zip_eq(attestation_presentations),
            transfer_session_id,
        )
        .await?;

        Ok(IssuanceResult { transfer_session_id })
    }

    /// Accepts an issuance session without previews using the PIN and returns the issued credentials as attestations,
    /// for the user to review. The issued credentials are kept in the session until they are stored by either
    /// [`Self::commit_issued_credentials`] or, for a PID, [`Self::commit_issued_pid`]. They are rejected by cancelling
    /// the session.
    #[instrument(skip_all)]
    #[sentry_capture_error]
    pub async fn issue_credentials_for_review(
        &mut self,
        pin: Pin,
    ) -> Result<VecNonEmpty<AttestationPresentation>, IssuanceError>
    where
        UR: UpdateableRepository<VersionState, TlsPinningConfig, Error = UpdatePolicyError>,
    {
        info!("Issuing credentials for review");

        let (attested_key, registration_data, config) = self.check_instruction_preconditions().await?;

        let ReceivedCredentials {
            credentials,
            organization,
            pid_purpose,
            ..
        } = self
            .receive_credentials(
                pin,
                (attested_key, registration_data, Arc::clone(&config)),
                PreviewMode::WithoutPreviews,
            )
            .await?;

        let pid_purpose_and_recovery_code_disclosure = match pid_purpose {
            // Check the recovery code in the issued PID against the one in the stored PID, if any. The issued PID is
            // not stored yet, so on a mismatch the issued credentials can simply be dropped. The disclosure is only
            // sent to the Wallet Provider when the PID is committed.
            Some(purpose) => Some((
                purpose,
                self.checked_recovery_code_disclosure(&credentials, &config.pid_attributes)
                    .await?,
            )),
            None => None,
        };

        let attestations = self
            .process_issued_credentials(&credentials, &organization, pid_purpose, &config.pid_attributes)
            .await?;

        // The attestations can be paired with the credentials by position, as `process_issued_credentials` keeps the
        // order of the credentials.
        let credentials = credentials.into_nonempty_iter().zip(attestations.clone()).collect();

        info!("Keeping issued credentials in session for review");
        let issuance_session = match pid_purpose_and_recovery_code_disclosure {
            Some((purpose, recovery_code_disclosure)) => WalletIssuanceSession::PidReceived {
                purpose,
                credentials,
                recovery_code_disclosure,
            },
            None => WalletIssuanceSession::GenericReceived { credentials },
        };
        self.session.replace(Session::Issuance(issuance_session));

        Ok(attestations)
    }

    /// Stores the credentials issued by [`Self::issue_credentials_for_review`], after the user has reviewed them. This
    /// is not meant for a PID, which is committed with [`Self::commit_issued_pid`] instead.
    #[instrument(skip_all)]
    #[sentry_capture_error]
    pub async fn commit_issued_credentials(&mut self) -> Result<(), IssuanceError> {
        info!("Committing issued credentials");

        self.check_session_preconditions()?;

        info!("Checking if there are received credentials");
        match self.session.take() {
            Some(Session::Issuance(WalletIssuanceSession::GenericReceived { credentials })) => {
                self.store_issued_credentials(credentials, None).await
            }
            session => {
                self.session = session;
                Err(IssuanceError::SessionState)
            }
        }
    }

    /// Stores the PID issued by [`Self::issue_credentials_for_review`], after the user has reviewed it. Before that,
    /// its recovery code is disclosed to the Wallet Provider using the PIN, which unblocks the keys of the issued PID.
    ///
    /// On an error, the issued PID is kept so that committing it can be retried, e.g. after entering an incorrect PIN.
    /// It is not kept if the wallet has been revoked or if the PIN times out or gets blocked. In the latter case, the
    /// wallet is reset during enrollment and locked during renewal (see [`Self::receive_credentials`]).
    #[instrument(skip_all)]
    #[sentry_capture_error]
    pub async fn commit_issued_pid(&mut self, pin: Pin) -> Result<IssuanceResult, IssuanceError>
    where
        UR: UpdateableRepository<VersionState, TlsPinningConfig, Error = UpdatePolicyError>,
    {
        info!("Committing issued PID");

        let (attested_key, registration_data, config) = self.check_instruction_preconditions().await?;

        info!("Checking if there is a received PID");
        if !matches!(
            self.session,
            Some(Session::Issuance(WalletIssuanceSession::PidReceived { .. }))
        ) {
            return Err(IssuanceError::SessionState);
        }

        // This is only done after checking the session, as it may finish an interrupted PIN change and refresh the
        // wallet certificate.
        let instruction_client = self
            .prepare_remote_instruction_client(pin, (attested_key, registration_data, config))
            .await?;

        // Take ownership of the received PID, now that we know that it exists.
        let Some(Session::Issuance(WalletIssuanceSession::PidReceived {
            purpose,
            credentials,
            recovery_code_disclosure,
        })) = self.session.take()
        else {
            return Err(IssuanceError::SessionState);
        };

        info!("Disclosing recovery code of the issued PID");
        let disclosure_result = self
            .disclose_recovery_code(recovery_code_disclosure.clone(), &instruction_client)
            .await;

        let transfer_session_id = match disclosure_result {
            Ok(transfer_session_id) => {
                // If we're doing PID renewal as opposed to enrolling, we don't want to transfer.
                transfer_session_id.filter(|_| purpose == PidIssuancePurpose::Enrollment)
            }
            // On a PIN timeout or block, reset the wallet during enrollment and lock it during renewal.
            Err(error @ IssuanceError::Instruction(InstructionError::Timeout { .. } | InstructionError::Blocked)) => {
                match purpose {
                    PidIssuancePurpose::Enrollment => {
                        self.reset_to_initial_state().await;
                    }
                    PidIssuancePurpose::Renewal => self.lock.lock(),
                }
                return Err(error);
            }
            // The revocation has already been handled by `disclose_recovery_code()`, which may have reset the wallet.
            Err(error @ IssuanceError::Instruction(InstructionError::AccountRevoked(_))) => return Err(error),
            Err(error) => {
                // Otherwise, keep the received PID, so that committing it can be retried, e.g. after entering an
                // incorrect PIN. The Wallet Provider accepts the same disclosure again, even if it already processed it
                // before.
                self.session = Some(Session::Issuance(WalletIssuanceSession::PidReceived {
                    purpose,
                    credentials,
                    recovery_code_disclosure,
                }));
                return Err(error);
            }
        };

        self.store_issued_credentials(credentials, transfer_session_id).await?;

        Ok(IssuanceResult { transfer_session_id })
    }

    /// Fetches the stored attestations that incoming credentials of `incoming_kinds` could renew, and returns a
    /// [`renewal_matcher`] for them. For PID issuance, `pid_config` should be provided: for every format of an incoming
    /// PID, stored PIDs of every configured PID attestation type in that format are then included, as a PID renews a
    /// stored PID of another PID attestation type.
    async fn fetch_renewal_matcher(
        &self,
        mut incoming_kinds: HashSet<CredentialKind>,
        pid_config: Option<&PidAttributesConfiguration>,
    ) -> Result<impl FnMut(Format, &CredentialContents) -> Option<Uuid>, IssuanceError> {
        if let Some(pid_config) = pid_config {
            let pid_kinds = pid_config
                .credential_kinds()
                .filter(|stored| {
                    incoming_kinds
                        .iter()
                        .any(|incoming| pid_renews_pid(incoming.as_ref(), *stored, pid_config))
                })
                .map(CredentialKindRef::into_owned)
                .collect::<Vec<_>>();
            incoming_kinds.extend(pid_kinds);
        }

        let stored = self
            .storage
            .read()
            .await
            .fetch_unique_attestations_by_credential_kinds(incoming_kinds)
            .await
            .map_err(IssuanceError::AttestationQuery)?;

        Ok(renewal_matcher(stored, pid_config, &TimeGenerator))
    }

    /// Creates an [`AttestationPresentation`] for every credential preview, in the same order. Its identity is that of
    /// the stored attestation the offered credential would renew, if any.
    async fn process_previews(
        &self,
        credential_previews: VecNonEmpty<OfferedCredentialPreview<'_>>,
        organization: &Organization,
        pid_purpose: Option<PidIssuancePurpose>,
        pid_config: &PidAttributesConfiguration,
    ) -> Result<VecNonEmpty<AttestationPresentation>, IssuanceError> {
        let mut matcher = self
            .fetch_renewal_matcher(
                credential_previews
                    .iter()
                    .map(|preview| preview.credential_kind().into_owned())
                    .collect(),
                pid_purpose.is_some().then_some(pid_config),
            )
            .await?;

        info!("successfully received token and previews from issuer");
        let attestations = credential_previews
            .into_nonempty_iter()
            .map(|preview_data| {
                // Find the stored attestation this preview renews, if any, to determine its database identity.
                let identity = matcher(preview_data.format, preview_data.credential_payload);

                AttestationPresentation::create_from_contents(
                    identity.map_or(AttestationIdentity::Ephemeral, |id| AttestationIdentity::Fixed { id }),
                    preview_data.format,
                    preview_data.credential_payload,
                    preview_data.metadata.clone(),
                    Box::new(organization.clone()),
                    pid_config,
                )
                .map_err(|error| IssuanceError::Attestation {
                    organization: Box::new(organization.clone()),
                    error,
                })
            })
            .collect::<Result<VecNonEmpty<_>, IssuanceError>>()?;

        Ok(attestations)
    }

    /// Creates an [`AttestationPresentation`] for every issued credential, in the same order. Its identity is that of
    /// the stored attestation the credential renews, if any.
    async fn process_issued_credentials(
        &mut self,
        credentials: &VecNonEmpty<CredentialWithMetadata>,
        organization: &Organization,
        pid_purpose: Option<PidIssuancePurpose>,
        pid_config: &PidAttributesConfiguration,
    ) -> Result<VecNonEmpty<AttestationPresentation>, IssuanceError> {
        let mut matcher = self
            .fetch_renewal_matcher(
                credentials
                    .nonempty_iter()
                    .map(|credential| credential.credential_kind().into_owned())
                    .collect(),
                pid_purpose.is_some().then_some(pid_config),
            )
            .await?;

        credentials
            .nonempty_iter()
            .map(|credential| {
                // Find the stored attestation this credential renews, if any, to determine its database identity.
                let identity = matcher(credential.copies.format(), &credential.contents);

                AttestationPresentation::create_from_contents(
                    identity.map_or(AttestationIdentity::Ephemeral, |id| AttestationIdentity::Fixed { id }),
                    credential.copies.format(),
                    &credential.contents,
                    credential.metadata.clone(),
                    Box::new(organization.clone()),
                    pid_config,
                )
                .map_err(|error| IssuanceError::Attestation {
                    organization: Box::new(organization.clone()),
                    error,
                })
            })
            .collect()
    }

    /// Accepts the issuance session using the PIN and receives the issued credentials, after which the issuance session
    /// is removed. The session is only accepted if it matches `expected_preview_mode`. On an error the session is kept,
    /// except if the wallet has been revoked, or for a PIN timeout or block during PID enrollment, which resets the
    /// wallet. That way, the user can start over with a new PIN. The wallet doesn't contain any attestations yet, so
    /// nothing is lost. During renewal, it does, so the wallet is only locked.
    async fn receive_credentials(
        &mut self,
        pin: Pin,
        (attested_key, registration_data, config): AttestedKeyRegistrationDataAndConfig<AKH>,
        expected_preview_mode: PreviewMode,
    ) -> Result<ReceivedCredentials<InstructionClient<S, AKH::AppleKey, AKH::GoogleKey, APC>>, IssuanceError> {
        info!("Checking if there is an active issuance session");
        let session_preview_mode = match &self.session {
            Some(Session::Issuance(issuance_session)) => match issuance_session.session_state() {
                Some(SessionState::IssuanceAuthorized {
                    preview_attestations: Some(_),
                    ..
                }) => PreviewMode::WithPreviews,
                Some(SessionState::IssuanceAuthorized {
                    preview_attestations: None,
                    ..
                }) => PreviewMode::WithoutPreviews,
                _ => return Err(IssuanceError::SessionState),
            },
            _ => return Err(IssuanceError::SessionState),
        };

        // Check this before using the PIN or contacting the issuer, so that a session with or without previews that is
        // accepted by the wrong method is left intact.
        if session_preview_mode != expected_preview_mode {
            return Err(IssuanceError::SessionState);
        }

        // Prepare the `RemoteEcdsaWscd` for signing using the provided PIN. This is only done after checking the
        // session, as it may finish an interrupted PIN change and refresh the wallet certificate.
        let instruction_client = self
            .prepare_remote_instruction_client(pin, (attested_key, registration_data, Arc::clone(&config)))
            .await?;

        let remote_wscd = RemoteEcdsaWscd::new(instruction_client.clone());

        // The session was checked above, but has to be borrowed mutably now that the instruction client is prepared.
        let Some(Session::Issuance(issuance_session)) = &mut self.session else {
            return Err(IssuanceError::SessionState);
        };

        let pid_purpose = issuance_session.pid_purpose();

        let Some(SessionState::IssuanceAuthorized {
            protocol_state,
            preview_attestations,
        }) = issuance_session.session_state_mut()
        else {
            return Err(IssuanceError::SessionState);
        };

        info!("Signing nonce using Wallet Provider");

        // Request as many copies per credential as the issuer will allow.
        let issuance_result = protocol_state
            .accept_issuance(
                NonZeroU8::MAX,
                config.accept_issuance_anchors(),
                &remote_wscd,
                &TimeGenerator,
            )
            .await
            .map_err(|error| Self::handle_accept_issuance_error(error, protocol_state));

        let issued_credentials_with_metadata = match issuance_result {
            // On a PIN timeout or block, reset the wallet during PID enrollment and lock it during PID renewal.
            Err(error @ IssuanceError::Instruction(InstructionError::Timeout { .. } | InstructionError::Blocked)) => {
                match pid_purpose {
                    Some(PidIssuancePurpose::Enrollment) => {
                        self.reset_to_initial_state().await;
                    }
                    Some(PidIssuancePurpose::Renewal) => self.lock.lock(),
                    None => {}
                }
                return Err(error);
            }
            // A revoked wallet cannot continue the session, so remove it, also if the wallet is not reset.
            Err(error @ IssuanceError::Instruction(InstructionError::AccountRevoked(data))) => {
                self.handle_wallet_revocation(data).await;
                self.session = None;
                return Err(error);
            }
            _ => issuance_result?,
        };

        let organization = protocol_state.issuer_registration().organization().clone();
        let preview_attestations = preview_attestations.take();

        info!("Issuance succeeded; removing issuance session state");
        self.session = None;

        Ok(ReceivedCredentials {
            credentials: issued_credentials_with_metadata,
            preview_attestations,
            organization,
            pid_purpose,
            instruction_client,
        })
    }

    /// Stores the transfer session ID, if any, and the issued credentials together with their attestations, then emits
    /// the updated attestations, notifications and recent history. A credential whose attestation has a fixed identity
    /// replaces the stored attestation with that identity, any other credential is stored as a new attestation.
    async fn store_issued_credentials(
        &mut self,
        credentials_and_attestations: impl IntoIterator<Item = (CredentialWithMetadata, AttestationPresentation)>,
        transfer_session_id: Option<TransferSessionId>,
    ) -> Result<(), IssuanceError> {
        if let Some(transfer_session_id) = transfer_session_id {
            self.storage
                .write()
                .await
                .insert_data(&TransferData {
                    transfer_session_id,
                    key_data: None,
                })
                .await
                .map_err(IssuanceError::TransferDataStorage)?;
        }

        let (existing, new): (Vec<_>, Vec<_>) = credentials_and_attestations
            .into_iter()
            .partition(|(_, presentation)| matches!(presentation.identity, AttestationIdentity::Fixed { .. }));

        info!("Attestations accepted, storing credentials in database");
        if !existing.is_empty() {
            self.storage
                .write()
                .await
                .update_credentials(Utc::now(), existing)
                .await
                .map_err(IssuanceError::AttestationStorage)?;
        }
        if !new.is_empty() {
            self.storage
                .write()
                .await
                .insert_credentials(Utc::now(), new)
                .await
                .map_err(IssuanceError::AttestationStorage)?;
        }

        self.emit_attestations().await?;
        self.emit_notifications().await?;
        self.emit_recent_history().await?;

        Ok(())
    }

    pub(super) fn handle_accept_issuance_error(
        error: WalletIssuanceError,
        issuance_session: &CID::Issuance,
    ) -> IssuanceError {
        match error {
            // We knowingly call unwrap() on the downcast to `RemoteEcdsaKeyError` here because we know
            // that it is the error type of the `RemoteEcdsaWscd` we provide above.
            WalletIssuanceError::PrivateKeyGeneration(error) => {
                match *error.downcast::<RemoteEcdsaKeyError>().unwrap() {
                    RemoteEcdsaKeyError::Instruction(error) => IssuanceError::Instruction(error),
                    RemoteEcdsaKeyError::Signature(error) => IssuanceError::Signature(error),
                    RemoteEcdsaKeyError::KeyNotFound(identifier) => IssuanceError::KeyNotFound(identifier),
                    RemoteEcdsaKeyError::MissingSignature => IssuanceError::MissingSignature,
                }
            }
            _ => IssuanceError::IssuerServer {
                organization: Box::new(issuance_session.issuer_registration().organization().clone()),
                error,
            },
        }
    }

    /// Sends the disclosure of the recovery code to the remote instruction endpoint of the Wallet Provider. Returns the
    /// ID of the transfer session that the Wallet Provider created, if any.
    async fn disclose_recovery_code<AK: AppleAttestedKey, GK: GoogleAttestedKey>(
        &mut self,
        recovery_code_disclosure: CheckedRecoveryCodeDisclosure,
        instruction_client: &InstructionClient<S, AK, GK, APC>,
    ) -> Result<Option<TransferSessionId>, IssuanceError> {
        let result = instruction_client
            .send(DiscloseRecoveryCode {
                recovery_code_disclosure: recovery_code_disclosure.into(),
                app_version: version().clone(),
            })
            .await;
        let result = self.check_result_for_wallet_revocation(result).await?;

        Ok(result.transfer_session_id.map(Into::into))
    }
}

/// Returns a function that determines which of the `stored_attestations` would be renewed for an incoming credential.
///
/// An incoming credential renews a stored attestation of the same format if either:
/// - their contents match according to [`CredentialContents::matches_existing`], or
/// - `pid_config` is provided and contains the credential kinds of both, regardless of their contents. This is how a
///   PID renews a stored PID, even when its attestation type differs. `pid_config` should only be provided for PID
///   issuance.
///
/// Of the matching stored attestations, the oldest one according to its UUIDv7 attestation id is chosen. Each stored
/// attestation is renewed by at most one incoming credential.
fn renewal_matcher(
    stored_attestations: Vec<StoredAttestationCopy>,
    pid_config: Option<&PidAttributesConfiguration>,
    time_generator: &impl Generator<DateTime<Utc>>,
) -> impl FnMut(Format, &CredentialContents) -> Option<Uuid> {
    let mut stored_contents_by_id = stored_attestations
        .into_iter()
        .map(|copy| {
            let attestation_id = copy.attestation_id();

            (attestation_id, (copy.format(), copy.into_credential_contents()))
        })
        .collect::<BTreeMap<_, _>>();

    move |format, contents| {
        let id = stored_contents_by_id
            .iter()
            .find_map(|(id, (stored_format, stored_contents))| {
                // The new credential is not a renewal of an existing credential if their formats differ.
                if *stored_format != format {
                    return None;
                }

                let pid_renewal = pid_config.is_some_and(|pid_config| {
                    pid_renews_pid(
                        CredentialKindRef::new(format, &contents.attestation_type),
                        CredentialKindRef::new(*stored_format, &stored_contents.attestation_type),
                        pid_config,
                    )
                });

                (pid_renewal || contents.matches_existing(stored_contents, time_generator)).then_some(*id)
            })?;

        // Remove the stored attestation from being considered for later incoming credentials, as a single attestation
        // cannot be renewed by multiple incoming credentials.
        stored_contents_by_id.remove(&id);

        Some(id)
    }
}

/// Whether an incoming credential of kind `incoming` renews a stored attestation of kind `stored` regardless of their
/// contents, i.e. both are PIDs in the same format.
fn pid_renews_pid(
    incoming: CredentialKindRef<'_>,
    stored: CredentialKindRef<'_>,
    pid_config: &PidAttributesConfiguration,
) -> bool {
    incoming.format == stored.format
        && pid_config.contains_credential_kind(incoming)
        && pid_config.contains_credential_kind(stored)
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::collections::HashMap;
    use std::collections::HashSet;
    use std::ops::Add;
    use std::sync::LazyLock;

    use attestation_data::attributes::Attribute;
    use attestation_data::credential_payload::CredentialPayload;
    use attestation_data::validity::ValidityWindow;
    use attestation_types::credential_format::Format;
    use attestation_types::credential_kind::CredentialKind;
    use attestation_types::pid_constants::PID_ATTESTATION_TYPE;
    use attestation_types::pid_constants::PID_GIVEN_NAME;
    use attestation_types::pid_constants::PID_MDOC_DOCTYPE;
    use attestation_types::pid_constants::pid_attestation_type;
    use chrono::Duration;
    use crypto::server_keys::generate::Ca;
    use futures::FutureExt;
    use itertools::Either;
    use mockall::predicate::*;
    use oauth::metadata::oauth_metadata::GrantType;
    use openid4vc::token::CredentialPreview;
    use openid4vc::wallet_issuance::IssuanceFlow;
    use openid4vc::wallet_issuance::OfferedCredentialMetadata;
    use openid4vc::wallet_issuance::credential::IssuedCredentialMetadata;
    use openid4vc::wallet_issuance::issuer_registration::IssuerRegistration;
    use openid4vc::wallet_issuance::mock::MockAuthorizationSession;
    use openid4vc::wallet_issuance::mock::MockAuthorizationSessionData;
    use openid4vc::wallet_issuance::mock::MockIssuanceSession;
    use openid4vc::wallet_issuance::mock::MockIssuanceSessionCredentialPreviews;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::Generate;
    use rstest::rstest;
    use sd_jwt::sd_jwt::DecodedSdJwt;
    use sd_jwt_vc_metadata::NormalizedTypeMetadata;
    use sd_jwt_vc_metadata::VerifiedTypeMetadataDocuments;
    use url::Url;
    use utils::generator::mock::MockTimeGenerator;
    use utils::vec_at_least::IntoNonEmptyIterator;
    use utils::vec_nonempty;
    use uuid::NoContext;
    use uuid::Timestamp;
    use uuid::Uuid;
    use wallet_account::messages::errors::AccountError;
    use wallet_account::messages::errors::AccountRevokedData;
    use wallet_account::messages::errors::IncorrectPinData;
    use wallet_account::messages::errors::PinTimeoutData;
    use wallet_account::messages::errors::RevocationReason;
    use wallet_account::messages::instructions::DiscloseRecoveryCodeResult;
    use wallet_account::messages::instructions::Instruction;
    use wallet_configuration::wallet_config::SdJwtPidClaims;

    use super::super::test;
    use super::super::test::TestWalletMockStorage;
    use super::super::test::WalletDeviceVendor;
    use super::*;
    use crate::account_provider::AccountProviderError;
    use crate::account_provider::AccountProviderResponseError;
    use crate::attestation::AttributeValue;
    use crate::pin::key::Pin;
    use crate::storage::ChangePinData;
    use crate::storage::InstructionData;
    use crate::storage::RegistrationData;
    use crate::storage::StorageState;
    use crate::storage::StoredAttestation;
    use crate::storage::StoredAttestationMetadata;
    use crate::storage::WalletEvent;
    use crate::storage::WithKeyIdentifier;
    use crate::wallet::state::CancelSessionError;
    use crate::wallet::test::AUTH_URL;
    use crate::wallet::test::ISSUER_KEY;
    use crate::wallet::test::create_example_credential_payload;
    use crate::wallet::test::create_example_pid_credential_payload;
    use crate::wallet::test::create_example_pid_mdoc;
    use crate::wallet::test::create_example_pid_preview_data;
    use crate::wallet::test::create_example_pid_sd_jwt;
    use crate::wallet::test::create_example_preview_data;
    use crate::wallet::test::create_preview_from_payload;
    use crate::wallet::test::create_wp_result;
    use crate::wallet::test::decoded_sd_jwt_from_credential_payload;
    use crate::wallet::test::example_pid_payload_and_metadata;
    use crate::wallet::test::example_stored_attestation_copy;
    use crate::wallet::test::mock_issuance_session;

    static DEFAULT_UI_LANGUAGE: LazyLock<LanguageTag> = LazyLock::new(|| "tlh".parse().unwrap());

    #[rstest]
    #[case(PidIssuancePurpose::Enrollment, false)]
    #[case(PidIssuancePurpose::Renewal, true)]
    #[tokio::test]
    async fn test_create_pid_issuance_auth_url(#[case] purpose: PidIssuancePurpose, #[case] pid_present: bool) {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        assert!(wallet.session.is_none());

        // Set up the credential issuer discovery mock
        wallet
            .issuance_discovery
            .expect_start_authorization_code_flow_sync()
            .withf(|selection| matches!(selection, CredentialSelection::All))
            .return_once(|_| {
                let mut authorization_session = MockAuthorizationSession::new();

                authorization_session
                    .expect_get_auth_url()
                    .return_const(Url::parse(AUTH_URL).unwrap());
                authorization_session
                    .expect_get_state()
                    .return_const("state".to_string());
                Ok(authorization_session)
            });

        // PID issuance considers a PID in either format, so all of the configured PID credential kinds
        // should be requested from storage.
        let expected_credential_kinds = wallet
            .config_repository
            .get()
            .pid_attributes
            .credential_kinds()
            .map(CredentialKindRef::into_owned)
            .collect::<HashSet<_>>();

        wallet
            .mut_storage()
            .expect_has_any_attestations_with_credential_kinds()
            .with(eq(expected_credential_kinds))
            .return_once(move |_| Ok(pid_present));
        wallet
            .mut_storage()
            .expect_upsert_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .return_once(move |data| {
                assert_eq!(data.purpose, Some(purpose));
                assert_eq!(data.authorization_session.auth_url.as_str(), AUTH_URL);
                assert_eq!(data.authorization_session.state, "state");
                Ok(())
            });

        // Have the `Wallet` generate an OAuth URL and test it.
        let auth_url = wallet
            .create_pid_issuance_auth_url(purpose)
            .await
            .expect("Could not generate PID issuance auth URL");

        assert!(auth_url.as_str().starts_with(AUTH_URL));
        assert!(wallet.session.is_some());
    }

    #[rstest]
    #[case(PidIssuancePurpose::Enrollment, true)]
    #[case(PidIssuancePurpose::Renewal, false)]
    #[tokio::test]
    async fn test_create_pid_issuance_auth_url_pid_mismatch(
        #[case] purpose: PidIssuancePurpose,
        #[case] pid_present: bool,
    ) {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        wallet
            .mut_storage()
            .expect_has_any_attestations_with_credential_kinds()
            .return_once(move |_| Ok(pid_present));

        // Enrolling when we already have a PID, or renewing when we don't have a PID, should result in an error.
        wallet
            .create_pid_issuance_auth_url(purpose)
            .await
            .expect_err("Generating auth URL for the wrong purpose should have failed");
    }

    #[rstest]
    #[tokio::test]
    async fn test_create_pid_issuance_auth_url_error_locked(
        #[values(PidIssuancePurpose::Enrollment, PidIssuancePurpose::Renewal)] purpose: PidIssuancePurpose,
    ) {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        wallet.lock();

        // Creating an OAuth URL on
        // a locked wallet should result in an error.
        let error = wallet
            .create_pid_issuance_auth_url(purpose)
            .await
            .expect_err("PID issuance auth URL generation should have resulted in error");

        assert_matches!(
            error,
            IssuanceError::CheckPreconditions(CheckPreconditionsError::Locked)
        );
    }

    #[rstest]
    #[tokio::test]
    async fn test_create_pid_issuance_auth_url_error_unregistered(
        #[values(PidIssuancePurpose::Enrollment, PidIssuancePurpose::Renewal)] purpose: PidIssuancePurpose,
    ) {
        // Prepare an unregistered wallet.
        let mut wallet = TestWalletMockStorage::new_unregistered(WalletDeviceVendor::Apple).await;

        // Creating an OAuth URL on an
        // unregistered wallet should result in an error.
        let error = wallet
            .create_pid_issuance_auth_url(purpose)
            .await
            .expect_err("PID issuance auth URL generation should have resulted in error");

        assert_matches!(
            error,
            IssuanceError::CheckPreconditions(CheckPreconditionsError::NotRegistered)
        );
    }

    #[rstest]
    #[tokio::test]
    async fn test_create_pid_issuance_auth_url_error_session_state_oauth(
        #[values(PidIssuancePurpose::Enrollment, PidIssuancePurpose::Renewal)] purpose: PidIssuancePurpose,
    ) {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Set up a mock OAuth session.
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Enrollment,
            session_state: SessionState::AuthorizationStarted {
                authorization_session: MockAuthorizationSession::new(),
            },
        }));
        wallet
            .mut_storage()
            .expect_delete_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .return_once(|| Ok(()));

        // Creating an OAuth URL on a `Wallet` that
        // has an active OAuth session should return an error.
        let error = wallet
            .create_pid_issuance_auth_url(purpose)
            .await
            .expect_err("PID issuance auth URL generation should have resulted in error");

        assert_matches!(error, IssuanceError::SessionState);
    }

    #[rstest]
    #[tokio::test]
    async fn test_create_pid_issuance_auth_url_error_session_state_pid_issuer(
        #[values(PidIssuancePurpose::Enrollment, PidIssuancePurpose::Renewal)] purpose: PidIssuancePurpose,
    ) {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Setup a mock OpenID4VCI session.
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose,
            session_state: SessionState::IssuanceAuthorized {
                preview_attestations: Some(vec_nonempty![AttestationPresentation::new_mock()]),
                protocol_state: MockIssuanceSession::default(),
            },
        }));

        // Creating an OAuth URL on a `Wallet` that has
        // an active OpenID4VCI session should return an error.
        let error = wallet
            .create_pid_issuance_auth_url(purpose)
            .await
            .expect_err("PID issuance auth URL generation should have resulted in error");

        assert_matches!(error, IssuanceError::SessionState);
    }

    #[tokio::test]
    async fn test_cancel_pid_issuance_oauth() {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Set up a mock OAuth session.
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Enrollment,
            session_state: SessionState::AuthorizationStarted {
                authorization_session: MockAuthorizationSession::new(),
            },
        }));
        wallet
            .mut_storage()
            .expect_delete_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .return_once(|| Ok(()));

        assert!(wallet.session.is_some());

        // Cancelling PID issuance should clear this session.
        wallet.cancel_session().await.expect("Could not cancel PID issuance");

        assert!(wallet.session.is_none());
    }

    #[tokio::test]
    async fn test_cancel_pid_issuance_delete_persisted_session_error_keeps_session() {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Enrollment,
            session_state: SessionState::AuthorizationStarted {
                authorization_session: MockAuthorizationSession::new(),
            },
        }));
        wallet
            .mut_storage()
            .expect_delete_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .return_once(|| Err(StorageError::NotOpened));

        let error = wallet
            .cancel_session()
            .await
            .expect_err("Cancelling PID issuance should have resulted in an error");

        assert_matches!(
            error,
            CancelSessionError::Issuance(IssuanceError::SessionStorage(StorageError::NotOpened))
        );
        assert_matches!(
            wallet.session,
            Some(Session::Issuance(WalletIssuanceSession::Pid {
                purpose: PidIssuancePurpose::Enrollment,
                ..
            }))
        );
    }

    #[tokio::test]
    async fn test_cancel_pid_issuance_pid() {
        // Prepare a registered and unlocked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Set up the `PidIssuerClient`
        let pid_issuer = {
            let mut client = MockIssuanceSession::new();
            client.expect_issuer().return_const(IssuerRegistration::new_mock());
            client
        };
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Enrollment,
            session_state: SessionState::IssuanceAuthorized {
                preview_attestations: Some(vec_nonempty![AttestationPresentation::new_mock()]),
                protocol_state: pid_issuer,
            },
        }));
        wallet
            .mut_storage()
            .expect_delete_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .return_once(|| Ok(()));

        // Cancelling PID issuance should not fail.
        wallet.cancel_session().await.expect("Could not cancel PID issuance");

        assert!(wallet.session.is_none());
    }

    #[tokio::test]
    async fn test_cancel_pid_issuance_error_locked() {
        // Prepare a registered and locked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        wallet.lock();

        // Cancelling PID issuance on a locked wallet should result in an error.
        let error = wallet
            .cancel_session()
            .await
            .expect_err("Cancelling PID issuance should have resulted in an error");

        assert_matches!(
            error,
            CancelSessionError::Preconditions(CheckPreconditionsError::Locked)
        );
    }

    #[tokio::test]
    async fn test_cancel_pid_issuance_error_unregistered() {
        // Prepare an unregistered wallet.
        let mut wallet = TestWalletMockStorage::new_unregistered(WalletDeviceVendor::Apple).await;

        // Cancelling PID issuance on an unregistered wallet should result in an error.
        let error = wallet
            .cancel_session()
            .await
            .expect_err("Cancelling PID issuance should have resulted in an error");

        assert_matches!(
            error,
            CancelSessionError::Preconditions(CheckPreconditionsError::NotRegistered)
        );
    }

    #[tokio::test]
    async fn test_cancel_pid_issuance_error_session_state() {
        // Prepare a registered and unlocked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Cancelling PID issuance on a wallet with no
        // active OAuth session should result in an error.
        let error = wallet
            .cancel_session()
            .await
            .expect_err("Cancelling PID issuance should have resulted in an error");

        assert_matches!(error, CancelSessionError::SessionState);
    }

    const REDIRECT_URI: &str = "redirect://here";

    #[rstest]
    #[tokio::test]
    async fn test_continue_issuance(
        #[values(None, Some(PidIssuancePurpose::Enrollment), Some(PidIssuancePurpose::Renewal))] pid_purpose: Option<
            PidIssuancePurpose,
        >,
    ) {
        // `setup_wallet_with_oauth_session_and_database_mock` already sets up the mock `start` expectation.
        let (mut wallet, redirect_uri) = setup_mock_wallet_in_authorization_state(pid_purpose).await;

        let stored = {
            let (sd_jwt, metadata) = create_example_pid_sd_jwt();
            StoredAttestationCopy::new(
                Uuid::new_v4(),
                Uuid::new_v4(),
                ValidityWindow::new_valid_mock(),
                WithKeyIdentifier {
                    key_identifier: "key".to_string(),
                    data: StoredAttestation::SdJwt(sd_jwt),
                },
                StoredAttestationMetadata::TypeMetadata(metadata),
                None,
                IssuerRegistration::new_mock(),
            )
        };
        // The stored PID is fetched both when matching the previews against it and when comparing its recovery code.
        wallet
            .mut_storage()
            .expect_fetch_unique_attestations_by_credential_kinds()
            .returning(move |_| Ok(vec![stored.clone()]));

        // Continuing PID issuance should result in one preview `Attestation`.
        let attestations = wallet
            .continue_issuance(redirect_uri)
            .await
            .expect("Could not continue PID issuance");
        let IssuanceContinueResult::Previews(attestations) = attestations else {
            panic!("issuance session should contain previews");
        };

        assert_eq!(attestations.len().get(), 1);

        let attestation = attestations.into_first();

        if pid_purpose.is_some() {
            // A new PID always overwrites an older PID
            assert_matches!(attestation.identity, AttestationIdentity::Fixed { .. });
        } else {
            assert_matches!(attestation.identity, AttestationIdentity::Ephemeral);
        }
        assert_eq!(attestation.attributes.len(), 4);
        assert_eq!(attestation.attributes[0].key, vec_nonempty!["family_name".to_string()]);
        assert_matches!(
            &attestation.attributes[0].value, AttributeValue::Text(string) if string == "De Bruijn"
        );
    }

    #[tokio::test]
    async fn test_continue_issuance_user_cancelled() {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;
        let mut authorization_session = MockAuthorizationSession::new();
        authorization_session
            .expect_start_issuance_sync()
            .return_once(|| Err(WalletIssuanceError::OAuth(OAuthError::Denied)));
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Enrollment,
            session_state: SessionState::AuthorizationStarted { authorization_session },
        }));
        wallet
            .mut_storage()
            .expect_delete_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .return_once(|| Ok(()));

        let denied_redirect = Url::parse(&(REDIRECT_URI.to_string() + "?error=access_denied&state=whatever")).unwrap();
        let error = wallet
            .continue_issuance(denied_redirect)
            .await
            .expect_err("Continuing PID issuance should have resulted in error");

        assert_matches!(error, IssuanceError::AuthorizationDenied);
    }

    #[tokio::test]
    async fn test_continue_pid_issuance_delete_persisted_session_error_keeps_session() {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Enrollment,
            session_state: SessionState::AuthorizationStarted {
                authorization_session: MockAuthorizationSession::new(),
            },
        }));
        wallet
            .mut_storage()
            .expect_delete_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .return_once(|| Err(StorageError::NotOpened));

        let error = wallet
            .continue_issuance(Url::parse(REDIRECT_URI).unwrap())
            .await
            .expect_err("Continuing PID issuance should have resulted in error");

        assert_matches!(error, IssuanceError::SessionStorage(StorageError::NotOpened));
        assert_matches!(
            wallet.session,
            Some(Session::Issuance(WalletIssuanceSession::Pid {
                purpose: PidIssuancePurpose::Enrollment,
                ..
            }))
        );
    }

    #[tokio::test]
    async fn test_continue_issuance_error_locked() {
        // Prepare a registered and locked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        wallet.lock();

        // Continuing PID issuance on a locked wallet should result in an error.
        let error = wallet
            .continue_issuance(Url::parse(REDIRECT_URI).unwrap())
            .await
            .expect_err("Continuing PID issuance should have resulted in error");

        assert_matches!(
            error,
            IssuanceError::CheckPreconditions(CheckPreconditionsError::Locked)
        );
    }

    #[tokio::test]
    async fn test_continue_issuance_error_unregistered() {
        // Prepare an unregistered wallet.
        let mut wallet = TestWalletMockStorage::new_unregistered(WalletDeviceVendor::Apple).await;

        // Continuing PID issuance on an unregistered wallet should result in an error.
        let error = wallet
            .continue_issuance(Url::parse(REDIRECT_URI).unwrap())
            .await
            .expect_err("Continuing PID issuance should have resulted in error");

        assert_matches!(
            error,
            IssuanceError::CheckPreconditions(CheckPreconditionsError::NotRegistered)
        );
    }

    #[tokio::test]
    async fn test_continue_issuance_error_session_state() {
        // Prepare a registered wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Continuing PID issuance on a wallet with no active OAuth session should result in an error.
        let error = wallet
            .continue_issuance(Url::parse(REDIRECT_URI).unwrap())
            .await
            .expect_err("Continuing PID issuance should have resulted in error");

        assert_matches!(error, IssuanceError::SessionState);
    }

    async fn setup_mock_wallet_in_authorization_state(
        purpose: Option<PidIssuancePurpose>,
    ) -> (TestWalletMockStorage, Url) {
        // Prepare a registered wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;
        let redirect_uri = Url::parse(REDIRECT_URI).unwrap();
        let mut authorization_session = MockAuthorizationSession::new();
        authorization_session.expect_start_issuance_sync().return_once(|| {
            let mut session = MockIssuanceSession::new();
            let (preview, normalized_metadata) =
                create_example_pid_preview_data(&MockTimeGenerator::default(), Format::SdJwt);
            session
                .expect_credential_previews()
                .return_const(vec_nonempty![(preview, normalized_metadata)].into());
            session.expect_issuer().return_const(IssuerRegistration::new_mock());
            Ok(session)
        });
        let session_state = SessionState::AuthorizationStarted { authorization_session };
        let issuance_session = match purpose {
            Some(purpose) => WalletIssuanceSession::Pid { purpose, session_state },
            None => WalletIssuanceSession::Generic { session_state },
        };
        wallet.session = Some(Session::Issuance(issuance_session));
        wallet
            .mut_storage()
            .expect_delete_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .return_once(|| Ok(()));
        (wallet, redirect_uri)
    }

    #[tokio::test]
    async fn test_continue_issuance_error_pid_issuer() {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;
        let redirect_uri = Url::parse(REDIRECT_URI).unwrap();

        // Set up the authorization session to return an error from start_issuance.
        let mut authorization_session = MockAuthorizationSession::new();
        authorization_session
            .expect_start_issuance_sync()
            .return_once(|| Err(WalletIssuanceError::GrantTypeNotSupported(GrantType::AuthorizationCode)));

        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Enrollment,
            session_state: SessionState::AuthorizationStarted { authorization_session },
        }));
        wallet
            .mut_storage()
            .expect_delete_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .return_once(|| Ok(()));

        // Continuing PID issuance on a wallet should forward this error.
        let error = wallet
            .continue_issuance(redirect_uri)
            .await
            .expect_err("Continuing PID issuance should have resulted in error");

        assert_matches!(error, IssuanceError::IssuanceSession { .. });
    }

    #[rstest]
    // An attestation that is identical to one that the wallet already has should overwrite the old one.
    #[case::non_pid_identical(
        None, vec_nonempty![Format::SdJwt], "some_attestation_type", Some(0), |preview| {preview}
    )]
    // An attestation that has a different format but is otherwise identical should not overwrite the existing one.
    #[case::non_pid_identical_mdoc(
        None, vec_nonempty![Format::MsoMdoc], "some_attestation_type", None, |preview| {preview}
    )]
    // Given two identical previews, onle the first one should overwerite an existing credential.
    #[case::non_pid_multiple_previews(
        None, vec_nonempty![Format::SdJwt, Format::SdJwt], "some_attestation_type", Some(0), |preview| {preview}
    )]
    // Only the existing SD-JWT credential should be overwritten.
    #[case::non_pid_multiple_formats1(
        None, vec_nonempty![Format::SdJwt, Format::MsoMdoc], "some_attestation_type", Some(0), |preview| {preview})]
    #[case::non_pid_multiple_formats2(
        None, vec_nonempty![Format::MsoMdoc, Format::SdJwt], "some_attestation_type", Some(1), |preview| {preview}
    )]
    // When the attestation_type is different from the one stored in the database, it should be considered as a new
    // attestation and the identity is None.
    #[case::non_pid_different(
        None, vec_nonempty![Format::SdJwt], "some_attestation_type", None, |mut preview: CredentialPreview| {
            preview.credential_payload.attestation_type = String::from("some_other_attestation_type");
            preview
        }
    )]
    // When the attestation already exists in the database, but the preview has a newer nbf, it should be considered as
    // a new attestation and the identity is None.
    #[case::non_pid_newer_nbf(
        None, vec_nonempty![Format::SdJwt], "some_attestation_type", None,|mut preview: CredentialPreview| {
            preview.credential_payload.not_before = Some(Utc::now().add(Duration::days(365)).into());
            preview
        }
    )]
    // A new PID always overwrites an older PID, even in cases where other attestation types would be overwritten.
    #[case::pid_enrollment(
        Some(PidIssuancePurpose::Enrollment), vec_nonempty![Format::SdJwt], PID_ATTESTATION_TYPE, Some(0), |preview| {preview}
    )]
    #[case::pid_renewal(
        Some(PidIssuancePurpose::Renewal), vec_nonempty![Format::SdJwt], PID_ATTESTATION_TYPE, Some(0), |preview| {preview}
    )]
    #[case::pid_renewal_newer_nbf(
        Some(PidIssuancePurpose::Renewal),
        vec_nonempty![Format::SdJwt],
        PID_ATTESTATION_TYPE,
        Some(0),
        |mut preview : CredentialPreview| {
            preview.credential_payload.not_before = Some(Utc::now().add(Duration::days(365)).into());
            preview
        }
    )]
    // However, the PID should not override a PID credential with the same attestation type but a different format.
    #[case::pid_renewal_multiple_formats1(
        Some(PidIssuancePurpose::Renewal),
        vec_nonempty![Format::SdJwt, Format::MsoMdoc],
        PID_ATTESTATION_TYPE,
        Some(0),
        |preview| {preview}
    )]
    #[case::pid_renewal_multiple_formats2(
        Some(PidIssuancePurpose::Renewal),
        vec_nonempty![Format::MsoMdoc, Format::SdJwt],
        PID_ATTESTATION_TYPE,
        Some(1),
        |preview| {preview}
    )]
    #[tokio::test]
    async fn test_continue_issuance_with_renewed_attestation(
        #[case] purpose: Option<PidIssuancePurpose>,
        #[case] preview_formats: VecNonEmpty<Format>,
        #[case] attestation_type: &str,
        #[case] expect_fixed_index: Option<usize>,
        #[case] modifier: impl Fn(CredentialPreview) -> CredentialPreview,
    ) {
        // Prepare a registered wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;
        let time_generator = MockTimeGenerator::default();

        let preview_count = preview_formats.len();
        let previews_and_metadata = preview_formats
            .into_nonempty_iter()
            .map(|format| {
                let (payload, metadata) = create_example_credential_payload(&time_generator, format, attestation_type);
                let preview = modifier(create_preview_from_payload(payload, format, format.to_string().into()));

                (preview, metadata)
            })
            .collect::<VecNonEmpty<_>>();

        let ca = Ca::generate_mock();
        let issuer_key_pair = ca.generate_issuer_mock().unwrap();

        let (payload, stored_metadata) =
            create_example_credential_payload(&time_generator, Format::SdJwt, attestation_type);
        let OfferedCredentialMetadata::TypeMetadata {
            normalized: type_metadata,
            ..
        } = stored_metadata
        else {
            panic!("an SD-JWT should be described by Type Metadata");
        };
        let sd_jwt = payload
            .into_signed_sd_jwt(Some(&type_metadata), &issuer_key_pair)
            .now_or_never()
            .unwrap()
            .unwrap();

        let attestation_id = Uuid::new_v4();
        let stored = StoredAttestationCopy::new(
            attestation_id,
            Uuid::new_v4(),
            ValidityWindow::new_valid_mock(),
            WithKeyIdentifier {
                key_identifier: "sd_jwt_key_identifier".to_string(),
                data: StoredAttestation::SdJwt(DecodedSdJwt::try_from(sd_jwt.into_verified()).unwrap()),
            },
            StoredAttestationMetadata::TypeMetadata(type_metadata),
            None,
            IssuerRegistration::new_mock(),
        );

        let attestation_id = stored.attestation_id();

        // The stored PID is fetched both when matching the previews against it and when
        // comparing its recovery code, which now both query by credential kind.
        let storage = wallet.mut_storage();
        storage
            .expect_fetch_unique_attestations_by_credential_kinds()
            .returning(move |_credential_kinds| Ok(vec![stored.clone()]));

        // Set up the `MockIssuanceSession` directly.
        let mut issuance_session = MockIssuanceSession::new();
        issuance_session
            .expect_credential_previews()
            .return_const(previews_and_metadata.into());
        issuance_session
            .expect_issuer()
            .return_const(IssuerRegistration::new_mock());

        let attestations = wallet
            .prepare_issuance_acceptance(issuance_session, purpose)
            .await
            .expect("Could not continue issuance");
        let IssuanceContinueResult::Previews(attestations) = attestations else {
            panic!("issuance session should contain previews");
        };

        assert_eq!(attestations.len(), preview_count);

        for (index, attestation) in attestations.iter().enumerate() {
            if expect_fixed_index.is_some_and(|expected_index| expected_index == index) {
                assert_matches!(&attestation.identity, AttestationIdentity::Fixed { id } if *id == attestation_id);
            } else {
                assert_matches!(&attestation.identity, AttestationIdentity::Ephemeral);
            }
        }
    }

    #[tokio::test]
    async fn test_prepare_issuance_acceptance_fetches_stored_attestations_by_type_and_format() {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;
        let time_generator = MockTimeGenerator::default();

        let (sd_jwt_preview, sd_jwt_type_metadata) = create_example_preview_data(
            &time_generator,
            Format::SdJwt,
            "sd_jwt_attestation_type",
            "sd_jwt_config_id".to_string().into(),
        );
        let (mdoc_preview, mdoc_type_metadata) = create_example_preview_data(
            &time_generator,
            Format::MsoMdoc,
            "mdoc_attestation_type",
            "mdoc_config_id".to_string().into(),
        );

        let expected_types_and_formats = HashSet::from([
            CredentialKind::new(Format::SdJwt, "sd_jwt_attestation_type".to_string()),
            CredentialKind::new(Format::MsoMdoc, "mdoc_attestation_type".to_string()),
        ]);

        wallet
            .mut_storage()
            .expect_fetch_unique_attestations_by_credential_kinds()
            .withf(move |actual_types_and_formats| actual_types_and_formats == &expected_types_and_formats)
            .return_once(|_| Ok(vec![]));

        let mut issuance_session = MockIssuanceSession::new();
        issuance_session.expect_credential_previews().return_const(
            vec_nonempty![
                (sd_jwt_preview, sd_jwt_type_metadata),
                (mdoc_preview, mdoc_type_metadata),
            ]
            .into(),
        );
        issuance_session
            .expect_issuer()
            .return_const(IssuerRegistration::new_mock());

        let attestations = wallet
            .prepare_issuance_acceptance(issuance_session, None)
            .await
            .expect("Could not process issuance previews");
        let IssuanceContinueResult::Previews(attestations) = attestations else {
            panic!("issuance session should contain previews");
        };

        assert_eq!(attestations.len().get(), 2);
        assert!(
            attestations
                .iter()
                .all(|attestation| matches!(attestation.identity, AttestationIdentity::Ephemeral))
        );
    }

    /// A PID renews the stored PID of the same format, even when the stored PID has another configured PID attestation
    /// type.
    #[tokio::test]
    async fn test_prepare_issuance_acceptance_pid_renews_stored_pid_of_other_attestation_type() {
        const RENEW_PID_ATTESTATION_TYPE: &str = "urn:example:pid:nl:2";

        let mut config = test::create_wallet_configuration();
        let stored_pid_claims = config.pid_attributes.sd_jwt[PID_ATTESTATION_TYPE].clone();
        config
            .pid_attributes
            .sd_jwt
            .insert(RENEW_PID_ATTESTATION_TYPE.to_string(), stored_pid_claims);

        let mut wallet =
            TestWalletMockStorage::new_registered_and_unlocked_with_config(WalletDeviceVendor::Apple, config).await;
        let time_generator = MockTimeGenerator::default();

        let (payload, metadata) = create_example_pid_credential_payload(&time_generator, Format::SdJwt);
        let OfferedCredentialMetadata::TypeMetadata {
            normalized: type_metadata,
            ..
        } = metadata
        else {
            panic!("an SD-JWT should be described by Type Metadata");
        };
        let stored = StoredAttestationCopy::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            ValidityWindow::new_valid_mock(),
            WithKeyIdentifier {
                key_identifier: "sd_jwt_key_identifier".to_string(),
                data: StoredAttestation::SdJwt(decoded_sd_jwt_from_credential_payload(
                    payload,
                    Some(&type_metadata),
                    &ISSUER_KEY.issuance_key,
                )),
            },
            StoredAttestationMetadata::TypeMetadata(type_metadata),
            None,
            IssuerRegistration::new_mock(),
        );
        let stored_attestation_id = stored.attestation_id();
        let stored_credential_kind = CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string());

        // Like the real storage, only return the stored PID when its credential kind is requested.
        wallet
            .mut_storage()
            .expect_fetch_unique_attestations_by_credential_kinds()
            .returning(move |credential_kinds| {
                // Only an SD-JWT PID is offered, which cannot renew a stored mdoc PID.
                assert!(credential_kinds.iter().all(|kind| kind.format == Format::SdJwt));

                Ok(credential_kinds
                    .contains(&stored_credential_kind)
                    .then(|| stored.clone())
                    .into_iter()
                    .collect())
            });

        let preview_data = create_example_preview_data(
            &time_generator,
            Format::SdJwt,
            RENEW_PID_ATTESTATION_TYPE,
            "config_id".to_string().into(),
        );
        let mut issuance_session = MockIssuanceSession::new();
        issuance_session
            .expect_credential_previews()
            .return_const(vec_nonempty![preview_data].into());
        issuance_session
            .expect_issuer()
            .return_const(IssuerRegistration::new_mock());

        let result = wallet
            .prepare_issuance_acceptance(issuance_session, Some(PidIssuancePurpose::Renewal))
            .await
            .expect("Could not process issuance previews");
        let IssuanceContinueResult::Previews(attestations) = result else {
            panic!("issuance session should contain previews");
        };

        let attestation = attestations.into_iter().exactly_one().unwrap();
        assert_matches!(attestation.identity, AttestationIdentity::Fixed { id } if id == stored_attestation_id);
    }

    #[rstest]
    #[tokio::test]
    async fn test_prepare_issuance_acceptance_without_previews(
        #[values(None, Some(PidIssuancePurpose::Enrollment), Some(PidIssuancePurpose::Renewal))] purpose: Option<
            PidIssuancePurpose,
        >,
    ) {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        let mut issuance_session = MockIssuanceSession::new();
        issuance_session
            .expect_credential_previews()
            .return_const(MockIssuanceSessionCredentialPreviews::none());
        issuance_session
            .expect_issuer()
            .return_const(IssuerRegistration::new_mock());

        let result = wallet
            .prepare_issuance_acceptance(issuance_session, purpose)
            .await
            .expect("Could not prepare issuance acceptance");

        assert_matches!(
            result,
            IssuanceContinueResult::NoPreviews { issuer }
                if &*issuer == IssuerRegistration::new_mock().organization()
        );
        assert_eq!(
            wallet.session.as_ref().and_then(|session| match session {
                Session::Issuance(session) => session.pid_purpose(),
                _ => None,
            }),
            purpose
        );
    }

    const OFFER_URI: &str =
        "openid-credential-offer://credential_offer?credential_offer_uri=https%3A%2F%2Fexample.com%2Foffer";

    #[tokio::test]
    async fn test_start_issuance_from_offer_authorization_code() {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        assert!(wallet.session.is_none());

        wallet
            .mut_storage()
            .expect_upsert_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .return_once(move |_| Ok(()));

        wallet
            .issuance_discovery
            .expect_start_sync()
            .withf(|selection| matches!(selection, CredentialSelection::All))
            .return_once(|_| {
                let mut session = MockAuthorizationSession::new();
                session
                    .expect_get_auth_url()
                    .return_const(Url::parse(AUTH_URL).unwrap());
                session.expect_get_state().return_const("some_state".to_string());
                Ok(IssuanceFlow::AuthorizationCode {
                    authorization_session: session,
                })
            });

        let result = wallet
            .start_issuance_from_offer(Url::parse(OFFER_URI).unwrap(), DEFAULT_UI_LANGUAGE.clone())
            .await
            .expect("Could not start issuance from offer");

        assert_matches!(result, IssuanceStartResult::AuthorizationUrl(url) if url.as_str().starts_with(AUTH_URL));
        assert!(wallet.session.is_some());
    }

    #[tokio::test]
    async fn test_start_issuance_from_offer_pre_authorized_code() {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        let time_generator = MockTimeGenerator::default();
        let (preview, normalized_metadata) = create_example_preview_data(
            &time_generator,
            Format::SdJwt,
            "some_attestation_type",
            "some_config_id".to_string().into(),
        );

        wallet
            .issuance_discovery
            .expect_start_sync()
            .withf(|selection| matches!(selection, CredentialSelection::All))
            .return_once(move |_| {
                let mut session = MockIssuanceSession::new();
                session
                    .expect_credential_previews()
                    .return_const(vec_nonempty![(preview, normalized_metadata)].into());
                session.expect_issuer().return_const(IssuerRegistration::new_mock());
                Ok(IssuanceFlow::PreAuthorizedCode {
                    issuance_session: session,
                })
            });

        wallet
            .mut_storage()
            .expect_fetch_unique_attestations_by_credential_kinds()
            .return_once(|_| Ok(vec![]));

        let result = wallet
            .start_issuance_from_offer(Url::parse(OFFER_URI).unwrap(), DEFAULT_UI_LANGUAGE.clone())
            .await
            .expect("Could not start issuance from offer");

        assert_matches!(result, IssuanceStartResult::Previews(attestations) if attestations.len().get() == 1);
        assert!(wallet.session.is_some());
    }

    #[tokio::test]
    async fn test_start_issuance_from_offer_error_locked() {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        wallet.lock();

        let error = wallet
            .start_issuance_from_offer(Url::parse(OFFER_URI).unwrap(), DEFAULT_UI_LANGUAGE.clone())
            .await
            .expect_err("Starting issuance from offer on a locked wallet should have resulted in an error");

        assert_matches!(
            error,
            IssuanceError::CheckPreconditions(CheckPreconditionsError::Locked)
        );
    }

    #[tokio::test]
    async fn test_start_issuance_from_offer_error_unregistered() {
        let mut wallet = TestWalletMockStorage::new_unregistered(WalletDeviceVendor::Apple).await;

        let error = wallet
            .start_issuance_from_offer(Url::parse(OFFER_URI).unwrap(), DEFAULT_UI_LANGUAGE.clone())
            .await
            .expect_err("Starting issuance from offer on an unregistered wallet should have resulted in an error");

        assert_matches!(
            error,
            IssuanceError::CheckPreconditions(CheckPreconditionsError::NotRegistered)
        );
    }

    #[tokio::test]
    async fn test_start_issuance_from_offer_error_session_state() {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Set up an active issuance session.
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Generic {
            session_state: SessionState::AuthorizationStarted {
                authorization_session: MockAuthorizationSession::new(),
            },
        }));

        // Starting issuance from offer with an active session should result in an error.
        let error = wallet
            .start_issuance_from_offer(Url::parse(OFFER_URI).unwrap(), DEFAULT_UI_LANGUAGE.clone())
            .await
            .expect_err("Starting issuance from offer with an active session should have resulted in an error");

        assert_matches!(error, IssuanceError::SessionState);
    }

    static PIN: LazyLock<Pin> = LazyLock::new(|| "051097".into());

    fn sd_jwt_pid() -> (
        WithKeyIdentifier<StoredAttestation>,
        IssuedCredentialMetadata,
        StoredAttestationMetadata,
    ) {
        let (sd_jwt, normalized_metadata) = create_example_pid_sd_jwt();
        let metadata_docs = VerifiedTypeMetadataDocuments::nl_pid_example();

        (
            WithKeyIdentifier {
                key_identifier: "key_id".to_string(),
                data: StoredAttestation::SdJwt(sd_jwt),
            },
            IssuedCredentialMetadata::TypeMetadata {
                verified: metadata_docs,
                normalized: normalized_metadata.clone(),
            },
            StoredAttestationMetadata::TypeMetadata(normalized_metadata),
        )
    }

    fn mdoc_pid() -> (
        WithKeyIdentifier<StoredAttestation>,
        IssuedCredentialMetadata,
        StoredAttestationMetadata,
    ) {
        let (mdoc, credential_metadata) = create_example_pid_mdoc(&SigningKey::generate());

        (
            WithKeyIdentifier {
                key_identifier: "key_id".to_string(),
                data: StoredAttestation::MsoMdoc(mdoc),
            },
            IssuedCredentialMetadata::CredentialMetadata(credential_metadata.clone()),
            StoredAttestationMetadata::CredentialMetadata(credential_metadata),
        )
    }

    #[rstest]
    #[case([sd_jwt_pid()])]
    #[case([sd_jwt_pid(), mdoc_pid()])]
    #[case([mdoc_pid(), sd_jwt_pid()])]
    // Receiving the PID twice in SD-JWT is unrealistic, but let's test it anyway.
    #[case([sd_jwt_pid(), sd_jwt_pid()])]
    #[tokio::test]
    async fn test_accept_pid_issuance(
        #[case] pid_credentials: impl IntoIterator<
            Item = (
                WithKeyIdentifier<StoredAttestation>,
                IssuedCredentialMetadata,
                StoredAttestationMetadata,
            ),
        >,
    ) {
        // Prepare a registered and unlocked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        wallet
            .mut_storage()
            .expect_fetch_unique_attestations()
            .return_once(|| Ok(vec![]));
        // Register mock document_callback
        let attestations_callback = test::setup_mock_attestations_callback(&mut wallet).await.unwrap();

        wallet
            .mut_storage()
            .expect_fetch_recent_wallet_events()
            .return_once(|| Ok(vec![]));
        // Register mock recent_history_callback
        let events = test::setup_mock_recent_history_callback(&mut wallet).await.unwrap();
        wallet.mut_storage().checkpoint();

        let (stored_attestations, stored_copies) = pid_credentials
            .into_iter()
            .map(|(stored_attestation, issued_metadata, stored_metadata)| {
                let stored_copy = StoredAttestationCopy::new(
                    Uuid::new_v4(),
                    Uuid::new_v4(),
                    ValidityWindow::new_valid_mock(),
                    stored_attestation.clone(),
                    stored_metadata,
                    None,
                    IssuerRegistration::new_mock(),
                );

                ((stored_attestation, issued_metadata), stored_copy)
            })
            .unzip::<_, _, Vec<_>, Vec<_>>();

        let credential_count = stored_attestations.len();
        let (pid_issuer, attestations) = mock_issuance_session(stored_attestations, Some(NonZeroU8::MAX));
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Enrollment,
            session_state: SessionState::IssuanceAuthorized {
                preview_attestations: Some(attestations),
                protocol_state: pid_issuer,
            },
        }));

        wallet
            .mut_storage()
            .expect_fetch_unique_attestations()
            .times(1)
            .return_once(|| Ok(stored_copies));

        wallet
            .mut_storage()
            .expect_fetch_unique_attestations_by_credential_kinds()
            .times(1)
            .returning(|_| Ok(vec![]));

        wallet
            .mut_storage()
            .expect_insert_credentials()
            .withf(|_, _| true)
            .returning(|_, _| Ok(()));

        setup_mock_instruction_storage(&mut wallet);

        wallet
            .mut_storage()
            .expect_fetch_recent_wallet_events()
            .times(1)
            .returning(|| {
                Ok(vec![WalletEvent::Issuance {
                    id: Uuid::new_v4(),
                    attestation: Box::new(AttestationPresentation::new_mock()),
                    timestamp: Utc::now(),
                    renewed: false,
                }])
            });

        // During enrollment, the transfer session id returned by the Wallet Provider should be stored.
        let transfer_session_id = Uuid::new_v4();
        setup_mock_recovery_code_instructions(&mut wallet, Some(transfer_session_id));

        wallet
            .mut_storage()
            .expect_insert_data::<TransferData>()
            .withf(move |data| data.transfer_session_id == transfer_session_id.into() && data.key_data.is_none())
            .times(1)
            .returning(|_| Ok(()));

        // Accept the PID issuance with the PIN.
        let result = wallet
            .accept_issuance(PIN.clone())
            .await
            .expect("Could not accept PID issuance");

        assert_eq!(result.transfer_session_id, Some(transfer_session_id.into()));

        {
            // Test which `Attestation` instances we have received through the callback.
            let attestations = attestations_callback.lock();

            // The first entry should be empty, because there are no mdocs in the database.
            assert_eq!(attestations.len(), 2);
            assert!(attestations[0].is_empty());

            // The second entry should contain a the PID attestations.
            assert_eq!(attestations[1].len(), credential_count);
            for attestation in &attestations[1] {
                assert_matches!(attestation.identity, AttestationIdentity::Fixed { id: _ });
                assert_eq!(attestation.attestation_type, pid_attestation_type(attestation.format));
            }

            // Test that one successful issuance event is logged
            let events = events.lock();
            assert_eq!(events.len(), 2);
            assert!(events[0].is_empty());
            assert_eq!(events[1].len(), 1);
            assert_matches!(&events[1][0], WalletEvent::Issuance { .. });

            assert!(wallet.has_registration());
            assert!(!wallet.is_locked());
        }

        wallet
            .mut_storage()
            .expect_has_any_attestations_with_credential_kinds()
            .return_once(|_| Ok(true));

        let err = wallet
            .create_pid_issuance_auth_url(PidIssuancePurpose::Enrollment)
            .await
            .expect_err("creating new PID issuance auth URL when there already is a PID should fail");
        assert_matches!(err, IssuanceError::PidAlreadyPresent);
    }

    fn setup_mock_instruction_storage(wallet: &mut TestWalletMockStorage) {
        wallet
            .mut_storage()
            .expect_fetch_data::<ChangePinData>()
            .returning(|| Ok(None));

        wallet
            .mut_storage()
            .expect_fetch_data::<InstructionData>()
            .returning(|| {
                Ok(Some(InstructionData {
                    instruction_sequence_number: 0,
                }))
            });

        wallet
            .mut_storage()
            .expect_upsert_data::<InstructionData>()
            .returning(|_| Ok(()));
    }

    /// Have the Wallet Provider accept the disclosure of the recovery code, returning `transfer_session_id`.
    fn setup_mock_recovery_code_instructions(wallet: &mut TestWalletMockStorage, transfer_session_id: Option<Uuid>) {
        Arc::get_mut(&mut wallet.account_provider_client)
            .unwrap()
            .expect_instruction_challenge()
            .once()
            .returning(|_, _| Ok(crypto::utils::random_bytes(32)));

        let wp_result = create_wp_result(DiscloseRecoveryCodeResult { transfer_session_id });

        Arc::get_mut(&mut wallet.account_provider_client)
            .unwrap()
            .expect_instruction()
            .once()
            .return_once(move |_, _: Instruction<DiscloseRecoveryCode>| Ok(wp_result));
    }

    #[tokio::test]
    async fn test_issue_credentials_for_review_and_commit() {
        // Prepare a registered and unlocked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        let (sd_jwt, sd_jwt_issued_metadata, _) = sd_jwt_pid();
        let (mdoc, mdoc_issued_metadata, _) = mdoc_pid();
        let (issuance_session, expected_attestations) = mock_issuance_session(
            [(sd_jwt, sd_jwt_issued_metadata), (mdoc, mdoc_issued_metadata)],
            Some(NonZeroU8::MAX),
        );
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Generic {
            session_state: SessionState::IssuanceAuthorized {
                preview_attestations: None,
                protocol_state: issuance_session,
            },
        }));

        setup_mock_instruction_storage(&mut wallet);

        // Without previews, the stored attestations to renew are looked up by the kinds of the issued credentials.
        let expected_credential_kinds = HashSet::from([
            CredentialKind::new(Format::SdJwt, pid_attestation_type(Format::SdJwt).to_string()),
            CredentialKind::new(Format::MsoMdoc, pid_attestation_type(Format::MsoMdoc).to_string()),
        ]);
        wallet
            .mut_storage()
            .expect_fetch_unique_attestations_by_credential_kinds()
            .with(eq(expected_credential_kinds))
            .times(1)
            .return_once(|_| Ok(vec![]));

        // As there are no stored attestations, every issued credential should be stored as a new attestation.
        let inserted_attestations = Arc::new(parking_lot::Mutex::new(Vec::new()));
        wallet.mut_storage().expect_insert_credentials().times(1).returning({
            let inserted_attestations = Arc::clone(&inserted_attestations);
            move |_, credentials| {
                *inserted_attestations.lock() = credentials.into_iter().map(|(_, attestation)| attestation).collect();
                Ok(())
            }
        });
        wallet.mut_storage().expect_update_credentials().never();

        wallet
            .mut_storage()
            .expect_fetch_unique_attestations()
            .returning(|| Ok(vec![]));

        wallet
            .mut_storage()
            .expect_fetch_recent_wallet_events()
            .returning(|| Ok(vec![]));

        let attestations = wallet
            .issue_credentials_for_review(PIN.clone())
            .await
            .expect("issuing credentials for review should succeed");

        // The attestation presentations are created from the issued credentials, without the PID recovery code.
        let expected_attestations = expected_attestations
            .into_iter()
            .map(|mut attestation| {
                attestation
                    .attributes
                    .retain(|attribute| attribute.key.last() != "recovery_code");
                attestation
            })
            .collect_vec();
        assert_eq!(attestations.into_inner(), expected_attestations);

        // The issued credentials should be kept in the session for review, without being stored yet.
        assert_matches!(
            wallet.session,
            Some(Session::Issuance(WalletIssuanceSession::GenericReceived { .. }))
        );
        assert!(inserted_attestations.lock().is_empty());

        wallet
            .commit_issued_credentials()
            .await
            .expect("committing the issued credentials should succeed");

        assert!(wallet.session.is_none());
        assert_eq!(*inserted_attestations.lock(), expected_attestations);
    }

    /// Tests that the attestations issued for review contain the identity of the stored attestation they renew, if any,
    /// and that committing them updates the renewed stored attestations and inserts the others as new attestations.
    #[rstest]
    // During PID issuance, an issued PID renews the stored PID of the same format, even when their contents differ.
    #[case::pid_renewal(
        Some(PidIssuancePurpose::Renewal), &[Format::SdJwt, Format::MsoMdoc], true, &[Format::SdJwt, Format::MsoMdoc]
    )]
    // Outside of PID issuance, an issued credential renews a stored attestation with the same contents...
    #[case::identical_contents(None, &[Format::SdJwt], false, &[Format::SdJwt])]
    // ...but not one with different contents.
    #[case::different_contents(None, &[Format::SdJwt], true, &[])]
    #[tokio::test]
    async fn test_issue_credentials_for_review_renewal(
        #[case] purpose: Option<PidIssuancePurpose>,
        #[case] stored_formats: &[Format],
        #[case] different_contents: bool,
        #[case] expected_renewed_formats: &[Format],
    ) {
        // Prepare a registered and unlocked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Have the mock OpenID4VCI session issue the PID in both formats, without previews.
        let (sd_jwt, sd_jwt_issued_metadata, _) = sd_jwt_pid();
        let (mdoc, mdoc_issued_metadata, _) = mdoc_pid();
        let (issuance_session, _) = mock_issuance_session(
            [(sd_jwt, sd_jwt_issued_metadata), (mdoc, mdoc_issued_metadata)],
            Some(NonZeroU8::MAX),
        );
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::new(
            purpose,
            SessionState::IssuanceAuthorized {
                preview_attestations: None,
                protocol_state: issuance_session,
            },
        )));

        // Have the storage contain a PID in each of `stored_formats`, optionally with a different given name than the
        // issued PID. The recovery code is the same, so that renewing the PID succeeds.
        let stored = stored_formats
            .iter()
            .map(|&format| {
                let (mut credential_payload, metadata, holder_key) = example_pid_payload_and_metadata(format);

                if different_contents {
                    let given_name_path = match format {
                        Format::MsoMdoc => vec![PID_MDOC_DOCTYPE, PID_GIVEN_NAME],
                        Format::SdJwt => vec![PID_GIVEN_NAME],
                    };
                    credential_payload
                        .contents
                        .attributes
                        .overwrite(given_name_path, Attribute::Text("Other Name".to_string()));
                }

                example_stored_attestation_copy(format, credential_payload, metadata, &holder_key)
            })
            .collect_vec();
        let stored_ids = stored
            .iter()
            .map(|copy| (copy.format(), copy.attestation_id()))
            .collect::<HashMap<_, _>>();

        // Like the actual storage, only return the stored attestations of the requested credential kinds.
        wallet
            .mut_storage()
            .expect_fetch_unique_attestations_by_credential_kinds()
            .returning(move |credential_kinds| {
                Ok(stored
                    .iter()
                    .filter(|copy| credential_kinds.contains(&copy.credential_kind().into_owned()))
                    .cloned()
                    .collect())
            });

        setup_mock_instruction_storage(&mut wallet);

        // During PID renewal, a transfer session id returned by the Wallet Provider should be ignored.
        if purpose.is_some() {
            setup_mock_recovery_code_instructions(&mut wallet, Some(Uuid::new_v4()));
        }
        wallet.mut_storage().expect_insert_data::<TransferData>().never();

        let updated_credentials = Arc::new(parking_lot::Mutex::new(Vec::new()));
        wallet.mut_storage().expect_update_credentials().returning({
            let updated_credentials = Arc::clone(&updated_credentials);
            move |_, credentials| {
                updated_credentials.lock().extend(credentials);
                Ok(())
            }
        });

        let inserted_credentials = Arc::new(parking_lot::Mutex::new(Vec::new()));
        wallet.mut_storage().expect_insert_credentials().returning({
            let inserted_credentials = Arc::clone(&inserted_credentials);
            move |_, credentials| {
                inserted_credentials.lock().extend(credentials);
                Ok(())
            }
        });

        wallet
            .mut_storage()
            .expect_fetch_unique_attestations()
            .returning(|| Ok(vec![]));

        wallet
            .mut_storage()
            .expect_fetch_recent_wallet_events()
            .returning(|| Ok(vec![]));

        let attestations = wallet
            .issue_credentials_for_review(PIN.clone())
            .await
            .expect("issuing credentials for review should succeed");

        // Nothing should be stored before the issued credentials are committed.
        assert!(updated_credentials.lock().is_empty());
        assert!(inserted_credentials.lock().is_empty());

        if purpose.is_some() {
            let result = wallet
                .commit_issued_pid(PIN.clone())
                .await
                .expect("committing the issued PID should succeed");

            assert!(result.transfer_session_id.is_none());
        } else {
            wallet
                .commit_issued_credentials()
                .await
                .expect("committing the issued credentials should succeed");
        }

        // Every credential should be paired with the attestation presentation of the same format, which carries the
        // identity of the stored attestation it renews, if any.
        let identities_by_format = |credentials: &[(CredentialWithMetadata, AttestationPresentation)]| {
            credentials
                .iter()
                .map(|(credential, attestation)| {
                    assert_eq!(credential.copies.format(), attestation.format);

                    (attestation.format, attestation.identity)
                })
                .collect::<HashMap<_, _>>()
        };

        let (expected_updated, expected_inserted): (HashMap<_, _>, HashMap<_, _>) =
            [Format::SdJwt, Format::MsoMdoc].into_iter().partition_map(|format| {
                if expected_renewed_formats.contains(&format) {
                    let id = stored_ids[&format];
                    Either::Left((format, AttestationIdentity::Fixed { id }))
                } else {
                    Either::Right((format, AttestationIdentity::Ephemeral))
                }
            });

        assert_eq!(identities_by_format(&updated_credentials.lock()), expected_updated);
        assert_eq!(identities_by_format(&inserted_credentials.lock()), expected_inserted);

        // The attestations for the review should already carry these identities.
        let reviewed_identities = attestations
            .iter()
            .map(|attestation| (attestation.format, attestation.identity))
            .collect::<HashMap<_, _>>();
        let expected_identities = expected_updated.into_iter().chain(expected_inserted).collect();
        assert_eq!(reviewed_identities, expected_identities);
    }

    #[tokio::test]
    async fn test_accept_pid_issuance_unregistered() {
        // Prepare an unregistered wallet.
        let mut wallet = TestWalletMockStorage::new_unregistered(WalletDeviceVendor::Apple).await;

        // Accepting PID issuance on an unregistered wallet should result in an error.
        let error = wallet
            .accept_issuance(PIN.clone())
            .await
            .expect_err("Accepting PID issuance should have resulted in an error");

        assert_matches!(
            error,
            IssuanceError::CheckPreconditions(CheckPreconditionsError::NotRegistered)
        );
    }

    #[tokio::test]
    async fn test_accept_pid_issuance_locked() {
        // Prepare a registered and locked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        wallet.lock();

        // Accepting PID issuance on a locked wallet should result in an error.
        let error = wallet
            .accept_issuance(PIN.clone())
            .await
            .expect_err("Accepting PID issuance should have resulted in an error");

        assert_matches!(
            error,
            IssuanceError::CheckPreconditions(CheckPreconditionsError::Locked)
        );

        assert!(wallet.has_registration());
        assert!(wallet.is_locked());
    }

    #[tokio::test]
    async fn test_accept_pid_issuance_session_state() {
        // Prepare a registered and unlocked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // The instruction client should not be prepared, which would check for an unfinished PIN change.
        wallet.mut_storage().expect_fetch_data::<ChangePinData>().never();

        // Accepting PID issuance on a `Wallet` with a `PidIssuerClient`
        // that has no session should result in an error.
        let error = wallet
            .accept_issuance(PIN.clone())
            .await
            .expect_err("Accepting PID issuance should have resulted in an error");

        assert_matches!(error, IssuanceError::SessionState);

        assert!(wallet.has_registration());
        assert!(!wallet.is_locked());
    }

    async fn test_accept_pid_issuance_error_remote_key(
        key_error: RemoteEcdsaKeyError,
        purpose: PidIssuancePurpose,
        expect_reset: bool,
    ) -> (TestWalletMockStorage, IssuanceError) {
        // Prepare a registered and unlocked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        if expect_reset {
            wallet.mut_storage().checkpoint();

            wallet.mut_storage().expect_clear().return_const(());
            wallet
                .mut_storage()
                .expect_state()
                .returning(|| Ok(StorageState::Uninitialized));
            wallet
                .mut_storage()
                .expect_fetch_data::<RegistrationData>()
                .return_once(|| Ok(None));
        }

        wallet
            .mut_storage()
            .expect_fetch_data::<ChangePinData>()
            .returning(|| Ok(None));

        // Have the mock OpenID4VCI session return a particular `RemoteEcdsaKeyError` upon accepting.
        let pid_issuer = {
            let mut client = MockIssuanceSession::new();
            client
                .expect_accept()
                .return_once(|_| Err(WalletIssuanceError::PrivateKeyGeneration(Box::new(key_error))));

            client.expect_issuer().return_const(IssuerRegistration::new_mock());

            client
        };
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose,
            session_state: SessionState::IssuanceAuthorized {
                preview_attestations: Some(vec_nonempty![AttestationPresentation::new_mock()]),
                protocol_state: pid_issuer,
            },
        }));

        // Accepting PID issuance should result in an error.
        let error = wallet
            .accept_issuance(PIN.clone())
            .await
            .expect_err("Accepting PID issuance should have resulted in an error");

        (wallet, error)
    }

    #[rstest]
    #[case(InstructionError::IncorrectPin{ attempts_left_in_round: 1, is_final_round: false }, false)]
    #[case(InstructionError::Timeout{ timeout_millis: 10_000 }, true)]
    #[case(InstructionError::Blocked, true)]
    #[case(InstructionError::InstructionValidation, false)]
    #[tokio::test]
    async fn test_accept_pid_issuance_error_instruction(
        #[case] instruction_error: InstructionError,
        #[case] is_pin_timeout_or_blocked: bool,
        #[values(PidIssuancePurpose::Enrollment, PidIssuancePurpose::Renewal)] purpose: PidIssuancePurpose,
    ) {
        // Only a PIN timeout or block during enrollment should reset the wallet.
        let expect_reset = is_pin_timeout_or_blocked && purpose == PidIssuancePurpose::Enrollment;

        let (wallet, error) = test_accept_pid_issuance_error_remote_key(
            RemoteEcdsaKeyError::from(instruction_error),
            purpose,
            expect_reset,
        )
        .await;

        // Test that this error is converted to the appropriate variant of `IssuanceError`.
        assert_matches!(error, IssuanceError::Instruction(_));

        // Test the state of the Wallet, based on if we expect a reset for this InstructionError.
        if expect_reset {
            assert!(!wallet.has_registration());
            assert!(wallet.is_locked());
            assert_matches!(
                wallet.storage.read().await.state().await.unwrap(),
                StorageState::Uninitialized
            );
        } else {
            // During renewal, a PIN timeout or block should only lock the wallet.
            assert!(wallet.has_registration());
            assert_eq!(wallet.is_locked(), is_pin_timeout_or_blocked);
            assert_matches!(wallet.storage.read().await.state().await.unwrap(), StorageState::Opened);
        }
    }

    #[tokio::test]
    async fn test_accept_pid_issuance_error_signature() {
        let (wallet, error) = test_accept_pid_issuance_error_remote_key(
            RemoteEcdsaKeyError::from(signature::Error::default()),
            PidIssuancePurpose::Enrollment,
            false,
        )
        .await;

        // Test that this error is converted to the appropriate variant of `IssuanceError`.
        assert_matches!(error, IssuanceError::Signature(_));

        assert!(wallet.has_registration());
        assert!(!wallet.is_locked());
    }

    #[tokio::test]
    async fn test_accept_pid_issuance_error_key_not_found() {
        let (wallet, error) = test_accept_pid_issuance_error_remote_key(
            RemoteEcdsaKeyError::KeyNotFound("not found".to_string()),
            PidIssuancePurpose::Enrollment,
            false,
        )
        .await;

        // Test that this error is converted to the appropriate variant of `IssuanceError`.
        assert_matches!(error, IssuanceError::KeyNotFound(_));

        assert!(wallet.has_registration());
        assert!(!wallet.is_locked());
    }

    #[tokio::test]
    async fn test_accept_pid_issuance_error_pid_issuer() {
        // Prepare a registered and unlocked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        wallet
            .mut_storage()
            .expect_fetch_data::<ChangePinData>()
            .returning(|| Ok(None));

        // Have the mock OpenID4VCI session return an error upon accepting.
        let pid_issuer = {
            let mut client = MockIssuanceSession::new();
            client
                .expect_accept()
                .return_once(|_| Err(WalletIssuanceError::PublicKeyMismatch));

            client.expect_issuer().return_const(IssuerRegistration::new_mock());

            client
        };
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Enrollment,
            session_state: SessionState::IssuanceAuthorized {
                preview_attestations: Some(vec_nonempty![AttestationPresentation::new_mock()]),
                protocol_state: pid_issuer,
            },
        }));

        // Accepting PID issuance should result in an error.
        let error = wallet
            .accept_issuance(PIN.clone())
            .await
            .expect_err("Accepting PID issuance should have resulted in an error");

        assert_matches!(error, IssuanceError::IssuerServer { .. });

        assert!(wallet.has_registration());
        assert!(!wallet.is_locked());
    }

    #[rstest]
    #[tokio::test]
    async fn test_pid_issuance_error_missing_pid_sd_jwt(#[values(true, false)] with_previews: bool) {
        // Prepare a registered and unlocked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Have the mock OpenID4VCI session issue the PID only in Mdoc format, with or without previews.
        let (mdoc_credential, metadata_documents, _) = mdoc_pid();
        let (pid_issuer, attestations) =
            mock_issuance_session([(mdoc_credential, metadata_documents)], Some(NonZeroU8::MAX));
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Enrollment,
            session_state: SessionState::IssuanceAuthorized {
                preview_attestations: with_previews.then_some(attestations),
                protocol_state: pid_issuer,
            },
        }));

        wallet
            .mut_storage()
            .expect_fetch_data::<ChangePinData>()
            .returning(|| Ok(None));

        // Accepting PID issuance should result in an error.
        let error = if with_previews {
            wallet
                .accept_issuance(PIN.clone())
                .await
                .expect_err("Accepting PID issuance should have resulted in an error")
        } else {
            wallet
                .issue_credentials_for_review(PIN.clone())
                .await
                .expect_err("Issuing the PID for review should have resulted in an error")
        };

        assert_matches!(error, IssuanceError::RecoveryCode(RecoveryCodeError::MissingPid));

        assert!(wallet.has_registration());
        assert!(!wallet.is_locked());
    }

    #[rstest]
    #[tokio::test]
    async fn test_pid_issuance_error_incorrect_recovery_code(#[values(true, false)] with_previews: bool) {
        // Prepare a registered and unlocked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Have the mock OpenID4VCI session issue an SD-JWT PID, with or without previews.
        let (sd_jwt_credential, metadata_documents, _) = sd_jwt_pid();
        let (pid_issuer, attestations) =
            mock_issuance_session([(sd_jwt_credential, metadata_documents)], Some(NonZeroU8::MAX));
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Renewal,
            session_state: SessionState::IssuanceAuthorized {
                preview_attestations: with_previews.then_some(attestations),
                protocol_state: pid_issuer,
            },
        }));

        // Have the storage contain a PID with a different recovery code than the issued PID.
        let (mut credential_payload, _) = CredentialPayload::nl_pid_example(&MockTimeGenerator::default());
        credential_payload
            .contents
            .attributes
            .overwrite(["recovery_code"], Attribute::Text("other_recovery_code".to_string()));
        let metadata = NormalizedTypeMetadata::nl_pid_example();
        let stored_sd_jwt =
            decoded_sd_jwt_from_credential_payload(credential_payload, Some(&metadata), &ISSUER_KEY.issuance_key);
        let stored_copy = StoredAttestationCopy::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            ValidityWindow::new_valid_mock(),
            WithKeyIdentifier {
                key_identifier: "key_id".to_string(),
                data: StoredAttestation::SdJwt(stored_sd_jwt),
            },
            StoredAttestationMetadata::TypeMetadata(metadata),
            None,
            IssuerRegistration::new_mock(),
        );

        // Only the stored PID should be looked up, to compare its recovery code.
        wallet
            .mut_storage()
            .expect_fetch_unique_attestations_by_credential_kinds()
            .times(1)
            .returning(move |_| Ok(vec![stored_copy.clone()]));

        setup_mock_instruction_storage(&mut wallet);

        // Accepting PID issuance, or issuing the PID for review, should result in an error, without the issued
        // credentials being stored (no expectation for `insert_credentials()`) or the recovery code being disclosed.
        let error = if with_previews {
            wallet
                .accept_issuance(PIN.clone())
                .await
                .expect_err("Accepting PID issuance should have resulted in an error")
        } else {
            wallet
                .issue_credentials_for_review(PIN.clone())
                .await
                .expect_err("Issuing the PID for review should have resulted in an error")
        };

        assert_matches!(
            error,
            IssuanceError::RecoveryCode(RecoveryCodeError::IncorrectRecoveryCode { .. })
        );

        assert!(wallet.session.is_none());
        assert!(wallet.has_registration());
        assert!(!wallet.is_locked());
    }

    #[tokio::test]
    async fn test_accept_pid_issuance_error_storage() {
        // Prepare a registered and unlocked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Have the mock OpenID4VCI session issue an SD-JWT PID.
        let (sd_jwt_credential, metadata_documents, _) = sd_jwt_pid();
        let (pid_issuer, attestations) =
            mock_issuance_session([(sd_jwt_credential, metadata_documents)], Some(NonZeroU8::MAX));
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Enrollment,
            session_state: SessionState::IssuanceAuthorized {
                preview_attestations: Some(attestations),
                protocol_state: pid_issuer,
            },
        }));

        wallet
            .mut_storage()
            .expect_fetch_unique_attestations_by_credential_kinds()
            .times(1)
            .returning(|_| Ok(vec![]));

        // Have the storage return an error on query.
        wallet
            .mut_storage()
            .expect_insert_credentials()
            .withf(|_, _| true)
            .returning(|_, _| Err(StorageError::AlreadyOpened));

        setup_mock_instruction_storage(&mut wallet);

        setup_mock_recovery_code_instructions(&mut wallet, None);

        // Accepting PID issuance should result in an error.
        let error = wallet
            .accept_issuance(PIN.clone())
            .await
            .expect_err("Accepting PID issuance should have resulted in an error");

        assert_matches!(error, IssuanceError::AttestationStorage(_));

        assert!(wallet.has_registration());
        assert!(!wallet.is_locked());
    }

    #[tokio::test]
    async fn test_issue_pid_for_review_error_attestation_query() {
        // Prepare a registered and unlocked wallet.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Have the mock OpenID4VCI session issue the PID in both formats, without previews.
        let (sd_jwt, sd_jwt_issued_metadata, _) = sd_jwt_pid();
        let (mdoc, mdoc_issued_metadata, _) = mdoc_pid();
        let (pid_issuer, _) = mock_issuance_session(
            [(sd_jwt, sd_jwt_issued_metadata), (mdoc, mdoc_issued_metadata)],
            Some(NonZeroU8::MAX),
        );
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Enrollment,
            session_state: SessionState::IssuanceAuthorized {
                preview_attestations: None,
                protocol_state: pid_issuer,
            },
        }));

        setup_mock_instruction_storage(&mut wallet);

        // Have the storage contain no PID, and return an error when looking up the stored attestations that the issued
        // credentials renew.
        let issued_credential_kinds = HashSet::from([
            CredentialKind::new(Format::SdJwt, pid_attestation_type(Format::SdJwt).to_string()),
            CredentialKind::new(Format::MsoMdoc, pid_attestation_type(Format::MsoMdoc).to_string()),
        ]);
        wallet
            .mut_storage()
            .expect_fetch_unique_attestations_by_credential_kinds()
            .times(2)
            .returning(move |credential_kinds| {
                if credential_kinds == issued_credential_kinds {
                    Err(StorageError::AlreadyOpened)
                } else {
                    Ok(vec![])
                }
            });

        // The recovery code should not be disclosed to the Wallet Provider, which would require an instruction
        // challenge, and nothing should be stored.
        Arc::get_mut(&mut wallet.account_provider_client)
            .unwrap()
            .expect_instruction_challenge()
            .never();
        wallet.mut_storage().expect_insert_data::<TransferData>().never();
        wallet.mut_storage().expect_update_credentials().never();
        wallet.mut_storage().expect_insert_credentials().never();

        let error = wallet
            .issue_credentials_for_review(PIN.clone())
            .await
            .expect_err("Issuing the PID for review should have resulted in an error");

        assert_matches!(error, IssuanceError::AttestationQuery(_));

        assert!(wallet.session.is_none());
        assert!(wallet.has_registration());
        assert!(!wallet.is_locked());
    }

    /// Let the Wallet Provider respond to `DiscloseRecoveryCode` instructions with the provided `responses`, in which
    /// `Ok` contains the ID of the transfer session to return.
    fn setup_mock_disclose_recovery_code(
        wallet: &mut TestWalletMockStorage,
        responses: impl IntoIterator<Item = Result<Option<Uuid>, AccountError>>,
    ) {
        let responses = responses.into_iter().collect_vec();
        let count = responses.len();
        let mut responses = responses.into_iter();

        let account_provider_client = Arc::get_mut(&mut wallet.account_provider_client).unwrap();

        account_provider_client
            .expect_instruction_challenge()
            .times(count)
            .returning(|_, _| Ok(crypto::utils::random_bytes(32)));

        account_provider_client.expect_instruction().times(count).returning(
            move |_, _: Instruction<DiscloseRecoveryCode>| {
                responses
                    .next()
                    .unwrap()
                    .map(|transfer_session_id| create_wp_result(DiscloseRecoveryCodeResult { transfer_session_id }))
                    .map_err(|error| AccountProviderError::Response(AccountProviderResponseError::Account(error, None)))
            },
        );
    }

    fn setup_mock_storage_for_finalize(wallet: &mut TestWalletMockStorage) {
        wallet
            .mut_storage()
            .expect_insert_credentials()
            .times(1)
            .returning(|_, _| Ok(()));

        wallet
            .mut_storage()
            .expect_fetch_unique_attestations()
            .returning(|| Ok(vec![]));

        wallet
            .mut_storage()
            .expect_fetch_recent_wallet_events()
            .returning(|| Ok(vec![]));
    }

    /// Returns a registered and unlocked wallet holding an SD-JWT PID that was issued for review without previews, in a
    /// PID issuance session for `pid_purpose` or in a generic issuance session if not.
    async fn wallet_with_received_pid(pid_purpose: Option<PidIssuancePurpose>) -> TestWalletMockStorage {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        let (sd_jwt, sd_jwt_issued_metadata, _) = sd_jwt_pid();
        let (issuance_session, _) = mock_issuance_session([(sd_jwt, sd_jwt_issued_metadata)], Some(NonZeroU8::MAX));
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::new(
            pid_purpose,
            SessionState::IssuanceAuthorized {
                preview_attestations: None,
                protocol_state: issuance_session,
            },
        )));

        setup_mock_instruction_storage(&mut wallet);

        // Have the storage contain no attestations, so neither a stored PID nor attestations to renew.
        wallet
            .mut_storage()
            .expect_fetch_unique_attestations_by_credential_kinds()
            .returning(|_| Ok(vec![]));

        wallet
            .issue_credentials_for_review(PIN.clone())
            .await
            .expect("issuing credentials for review should succeed");

        wallet
    }

    #[rstest]
    #[tokio::test]
    async fn test_issuance_error_preview_mode_mismatch(#[values(true, false)] with_previews: bool) {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // The instruction client should not be prepared, which would check for an unfinished PIN change.
        wallet.mut_storage().expect_fetch_data::<ChangePinData>().never();

        // The issuer should not be contacted (no expectation for `accept()`).
        let (sd_jwt, sd_jwt_issued_metadata, _) = sd_jwt_pid();
        let (issuance_session, attestations) = mock_issuance_session([(sd_jwt, sd_jwt_issued_metadata)], None);
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Generic {
            session_state: SessionState::IssuanceAuthorized {
                preview_attestations: with_previews.then_some(attestations),
                protocol_state: issuance_session,
            },
        }));

        // Issuing a session with previews for review, or accepting a session without previews, should fail.
        let error = if with_previews {
            wallet
                .issue_credentials_for_review(PIN.clone())
                .await
                .expect_err("issuing credentials for review should fail")
        } else {
            wallet
                .accept_issuance(PIN.clone())
                .await
                .expect_err("accepting issuance should fail")
        };

        assert_matches!(error, IssuanceError::SessionState);

        // The session should be left intact.
        assert_matches!(
            &wallet.session,
            Some(Session::Issuance(WalletIssuanceSession::Generic {
                session_state: SessionState::IssuanceAuthorized { preview_attestations, .. },
            })) if preview_attestations.is_some() == with_previews
        );
    }

    #[tokio::test]
    async fn test_commit_issued_credentials_error_received_pid() {
        let mut wallet = wallet_with_received_pid(Some(PidIssuancePurpose::Enrollment)).await;

        // Committing a received PID as generic credentials should fail, without storing anything (no expectation for
        // `insert_credentials()`).
        let error = wallet
            .commit_issued_credentials()
            .await
            .expect_err("committing issued credentials should fail");

        assert_matches!(error, IssuanceError::SessionState);

        // The received PID should be kept.
        assert_matches!(
            &wallet.session,
            Some(Session::Issuance(WalletIssuanceSession::PidReceived { .. }))
        );
    }

    #[tokio::test]
    async fn test_commit_issued_pid_error_received_credentials() {
        let mut wallet = wallet_with_received_pid(None).await;

        // The instruction client should not be prepared, which would check for an unfinished PIN change.
        wallet.mut_storage().checkpoint();
        wallet.mut_storage().expect_fetch_data::<ChangePinData>().never();

        // Committing generic credentials as a PID should fail, without disclosing anything to the Wallet Provider (no
        // expectation for instructions) or storing anything.
        let error = wallet
            .commit_issued_pid(PIN.clone())
            .await
            .expect_err("committing issued PID should fail");

        assert_matches!(error, IssuanceError::SessionState);

        // The received credentials should be kept.
        assert_matches!(
            &wallet.session,
            Some(Session::Issuance(WalletIssuanceSession::GenericReceived { .. }))
        );
    }

    #[rstest]
    #[case::enrollment(PidIssuancePurpose::Enrollment, true)]
    #[case::renewal(PidIssuancePurpose::Renewal, false)]
    #[tokio::test]
    async fn test_commit_issued_pid(#[case] purpose: PidIssuancePurpose, #[case] expect_transfer: bool) {
        let mut wallet = wallet_with_received_pid(Some(purpose)).await;

        // Have the Wallet Provider return a transfer session upon disclosure of the recovery code.
        let transfer_session_id = Uuid::new_v4();
        setup_mock_disclose_recovery_code(&mut wallet, [Ok(Some(transfer_session_id))]);

        // The transfer session should only be stored during enrollment.
        wallet
            .mut_storage()
            .expect_insert_data::<TransferData>()
            .withf(move |data| data.transfer_session_id == transfer_session_id.into())
            .times(usize::from(expect_transfer))
            .returning(|_| Ok(()));

        setup_mock_storage_for_finalize(&mut wallet);

        let result = wallet
            .commit_issued_pid(PIN.clone())
            .await
            .expect("committing issued PID should succeed");

        assert_eq!(
            result.transfer_session_id,
            expect_transfer.then_some(transfer_session_id.into())
        );
        assert!(wallet.session.is_none());
    }

    #[tokio::test]
    async fn test_commit_issued_pid_error_incorrect_pin_retry() {
        let mut wallet = wallet_with_received_pid(Some(PidIssuancePurpose::Renewal)).await;

        // Have the Wallet Provider reject the first disclosure because of an incorrect PIN and accept the second.
        setup_mock_disclose_recovery_code(
            &mut wallet,
            [
                Err(AccountError::IncorrectPin(IncorrectPinData {
                    attempts_left_in_round: 2,
                    is_final_round: false,
                })),
                Ok(None),
            ],
        );

        // The PID should only be stored once.
        setup_mock_storage_for_finalize(&mut wallet);

        let error = wallet
            .commit_issued_pid(PIN.clone())
            .await
            .expect_err("committing issued PID should fail");

        assert_matches!(error, IssuanceError::Instruction(InstructionError::IncorrectPin { .. }));

        // The received PID should be kept, so that committing it can be retried.
        assert_matches!(
            &wallet.session,
            Some(Session::Issuance(WalletIssuanceSession::PidReceived { .. }))
        );

        wallet
            .commit_issued_pid(PIN.clone())
            .await
            .expect("committing issued PID again should succeed");

        assert!(wallet.session.is_none());
    }

    #[rstest]
    #[case::timeout(AccountError::PinTimeout(PinTimeoutData{ time_left_in_ms: 10_000 }))]
    #[case::blocked(AccountError::AccountBlocked)]
    #[tokio::test]
    async fn test_commit_issued_pid_error_pin_timeout_or_blocked(
        #[case] account_error: AccountError,
        #[values(PidIssuancePurpose::Enrollment, PidIssuancePurpose::Renewal)] purpose: PidIssuancePurpose,
    ) {
        let mut wallet = wallet_with_received_pid(Some(purpose)).await;

        // Only during enrollment should the wallet be reset, so only then have the storage support resetting it.
        let expect_reset = purpose == PidIssuancePurpose::Enrollment;
        if expect_reset {
            wallet.mut_storage().checkpoint();
            wallet.mut_storage().expect_clear().return_const(());
            wallet
                .mut_storage()
                .expect_state()
                .returning(|| Ok(StorageState::Uninitialized));
            wallet
                .mut_storage()
                .expect_fetch_data::<RegistrationData>()
                .return_once(|| Ok(None));
            setup_mock_instruction_storage(&mut wallet);
        }

        // Have the Wallet Provider reject the disclosure. Nothing should be stored (no expectations).
        setup_mock_disclose_recovery_code(&mut wallet, [Err(account_error)]);

        let error = wallet
            .commit_issued_pid(PIN.clone())
            .await
            .expect_err("committing issued PID should fail");

        assert_matches!(
            error,
            IssuanceError::Instruction(InstructionError::Timeout { .. } | InstructionError::Blocked)
        );

        // The received PID should be removed and the wallet locked in both cases.
        assert!(wallet.session.is_none());
        assert_eq!(wallet.has_registration(), !expect_reset);
        assert!(wallet.is_locked());
    }

    #[tokio::test]
    async fn test_commit_issued_pid_error_revoked() {
        let mut wallet = wallet_with_received_pid(Some(PidIssuancePurpose::Enrollment)).await;

        let revocation_data = AccountRevokedData {
            revocation_reason: RevocationReason::AdminRequest,
            can_register_new_account: true,
        };
        setup_mock_disclose_recovery_code(&mut wallet, [Err(AccountError::AccountRevoked(revocation_data))]);

        // The revocation should be stored, but not the PID (no expectation for `insert_credentials()`).
        wallet
            .mut_storage()
            .expect_insert_data::<AccountRevokedData>()
            .times(1)
            .returning(|_| Ok(()));

        let error = wallet
            .commit_issued_pid(PIN.clone())
            .await
            .expect_err("committing issued PID should fail");

        assert_matches!(error, IssuanceError::Instruction(InstructionError::AccountRevoked(data)) if data == revocation_data);

        // The received PID should not be kept, while the wallet remains registered.
        assert!(wallet.session.is_none());
        assert!(wallet.has_registration());
    }

    #[tokio::test]
    async fn test_cancel_session_received_pid() {
        let mut wallet = wallet_with_received_pid(Some(PidIssuancePurpose::Enrollment)).await;

        wallet
            .mut_storage()
            .expect_delete_data::<PersistedIssuanceSessionData<MockAuthorizationSessionData>>()
            .return_once(|| Ok(()));

        // Cancelling should neither disclose the recovery code (no expectations for instructions) nor store the PID (no
        // expectation for `insert_credentials()`).
        wallet
            .cancel_session()
            .await
            .expect("cancelling the session should succeed");

        assert!(wallet.session.is_none());
    }

    #[test]
    fn test_renewal_matcher() {
        let ca = Ca::generate_mock();
        let issuer_key_pair = ca.generate_issuer_mock().unwrap();

        let time_generator = MockTimeGenerator::default();

        let (payload, metadata) = create_example_pid_credential_payload(&time_generator, Format::SdJwt);
        let OfferedCredentialMetadata::TypeMetadata {
            normalized: type_metadata,
            ..
        } = metadata
        else {
            panic!("an SD-JWT should be described by Type Metadata");
        };
        let sd_jwt = payload
            .into_signed_sd_jwt(Some(&type_metadata), &issuer_key_pair)
            .now_or_never()
            .unwrap()
            .unwrap();

        let attestation_id = Uuid::new_v4();
        let stored = StoredAttestationCopy::new(
            attestation_id,
            Uuid::new_v4(),
            ValidityWindow::new_valid_mock(),
            WithKeyIdentifier {
                key_identifier: "sd_jwt_key_identifier".to_string(),
                data: StoredAttestation::SdJwt(DecodedSdJwt::try_from(sd_jwt.into_verified()).unwrap()),
            },
            StoredAttestationMetadata::TypeMetadata(type_metadata),
            None,
            IssuerRegistration::new_mock(),
        );

        // When the attestation already exists in the database, we expect the identity to be known.
        let (preview, _) = create_example_pid_preview_data(&time_generator, Format::SdJwt);
        let mut matcher = renewal_matcher(vec![stored.clone()], None, &time_generator);
        assert_eq!(
            matcher(preview.format, &preview.credential_payload),
            Some(attestation_id)
        );

        // When the existing attestation has a different format, the identity is None.
        let (preview, _) = create_example_pid_preview_data(&time_generator, Format::MsoMdoc);
        let mut matcher = renewal_matcher(vec![stored.clone()], None, &time_generator);
        assert_eq!(matcher(preview.format, &preview.credential_payload), None);

        // When the same attestation is offered twice, we expect only the first identity to be known.
        let (preview, _) = create_example_pid_preview_data(&time_generator, Format::SdJwt);
        let mut matcher = renewal_matcher(vec![stored.clone()], None, &time_generator);
        assert_eq!(
            matcher(preview.format, &preview.credential_payload),
            Some(attestation_id)
        );
        assert_eq!(matcher(preview.format, &preview.credential_payload), None);

        // When the attestation already exists in the database, but the preview has a newer nbf, it should be considered
        // as a new attestation and the identity is None.
        let (mut preview, _) = create_example_pid_preview_data(&time_generator, Format::SdJwt);
        preview.credential_payload.not_before = Some(Utc::now().add(Duration::days(365)).into());
        let mut matcher = renewal_matcher(vec![stored.clone()], None, &time_generator);
        assert_eq!(matcher(preview.format, &preview.credential_payload), None);

        // When the attestation doesn't exists in the database, the identity is None.
        let (mut preview, _) = create_example_pid_preview_data(&time_generator, Format::SdJwt);
        preview.credential_payload.attestation_type = String::from("att_type_1");
        let mut matcher = renewal_matcher(vec![stored.clone()], None, &time_generator);
        assert_eq!(matcher(preview.format, &preview.credential_payload), None);

        // If the attestation is the PID, then its identity should match the identity of a stored PID
        // even when that wouldn't be the case for non-PID attestations.
        let paths = SdJwtPidClaims {
            login_path: vec_nonempty!["login".parse().unwrap()],
            recovery_code_path: vec_nonempty!["recovery_code".parse().unwrap()],
        };
        let pid_config: PidAttributesConfiguration = PidAttributesConfiguration {
            mso_mdoc: HashMap::new(),
            sd_jwt: HashMap::from([
                (PID_ATTESTATION_TYPE.to_string(), paths.clone()),
                ("att_type_1".to_string(), paths),
            ]),
        };
        let (mut preview, _) = create_example_pid_preview_data(&time_generator, Format::SdJwt);
        preview.credential_payload.attestation_type = String::from("att_type_1");
        let mut matcher = renewal_matcher(vec![stored], Some(&pid_config), &time_generator);
        assert_eq!(
            matcher(preview.format, &preview.credential_payload),
            Some(attestation_id)
        );
    }

    /// When several stored attestations match, the oldest one according to its UUIDv7 attestation id is matched first,
    /// regardless of the order in which the stored attestations are provided.
    #[test]
    fn test_renewal_matcher_oldest_first() {
        let ca = Ca::generate_mock();
        let issuer_key_pair = ca.generate_issuer_mock().unwrap();

        let time_generator = MockTimeGenerator::default();

        let (payload, metadata) = create_example_pid_credential_payload(&time_generator, Format::SdJwt);
        let OfferedCredentialMetadata::TypeMetadata {
            normalized: type_metadata,
            ..
        } = metadata
        else {
            panic!("an SD-JWT should be described by Type Metadata");
        };
        let sd_jwt = payload
            .into_signed_sd_jwt(Some(&type_metadata), &issuer_key_pair)
            .now_or_never()
            .unwrap()
            .unwrap();
        let sd_jwt = DecodedSdJwt::try_from(sd_jwt.into_verified()).unwrap();

        let stored_copy = |attestation_id: Uuid| {
            StoredAttestationCopy::new(
                attestation_id,
                Uuid::new_v4(),
                ValidityWindow::new_valid_mock(),
                WithKeyIdentifier {
                    key_identifier: "sd_jwt_key_identifier".to_string(),
                    data: StoredAttestation::SdJwt(sd_jwt.clone()),
                },
                StoredAttestationMetadata::TypeMetadata(type_metadata.clone()),
                None,
                IssuerRegistration::new_mock(),
            )
        };

        let oldest_id = Uuid::new_v7(Timestamp::from_unix(NoContext, 1, 0));
        let newest_id = Uuid::new_v7(Timestamp::from_unix(NoContext, 2, 0));

        // Provide the newest attestation first, so that matching in the order of the input fails this test.
        let stored = vec![stored_copy(newest_id), stored_copy(oldest_id)];

        // The same attestation offered twice renews a different stored attestation each time, the oldest one first.
        let (preview, _) = create_example_pid_preview_data(&time_generator, Format::SdJwt);
        let mut matcher = renewal_matcher(stored, None, &time_generator);
        assert_eq!(matcher(preview.format, &preview.credential_payload), Some(oldest_id));
        assert_eq!(matcher(preview.format, &preview.credential_payload), Some(newest_id));
    }

    #[tokio::test]
    async fn test_accept_issuance_error_revoked_user_request() {
        // UserRequest revocation always resets the wallet, regardless of session type.
        let (wallet, error) = test_accept_pid_issuance_error_remote_key(
            RemoteEcdsaKeyError::Instruction(InstructionError::AccountRevoked(AccountRevokedData {
                revocation_reason: RevocationReason::UserRequest,
                can_register_new_account: true,
            })),
            PidIssuancePurpose::Enrollment,
            true,
        )
        .await;

        assert_matches!(
            error,
            IssuanceError::Instruction(InstructionError::AccountRevoked(AccountRevokedData {
                revocation_reason: RevocationReason::UserRequest,
                can_register_new_account: true,
            }))
        );
        assert!(!wallet.has_registration());
        assert!(wallet.is_locked());
        assert!(wallet.session.is_none());
        assert_matches!(
            wallet.storage.read().await.state().await.unwrap(),
            StorageState::Uninitialized
        );
    }

    #[tokio::test]
    async fn test_accept_issuance_error_revoked_admin_request() {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        wallet
            .mut_storage()
            .expect_fetch_data::<ChangePinData>()
            .returning(|| Ok(None));

        // AdminRequest revocation stores the revocation reason without resetting the wallet.
        wallet
            .mut_storage()
            .expect_insert_data::<AccountRevokedData>()
            .times(1)
            .returning(|_| Ok(()));

        let pid_issuer = {
            let mut client = MockIssuanceSession::new();
            client.expect_accept().return_once(|_| {
                Err(WalletIssuanceError::PrivateKeyGeneration(Box::new(
                    RemoteEcdsaKeyError::Instruction(InstructionError::AccountRevoked(AccountRevokedData {
                        revocation_reason: RevocationReason::AdminRequest,
                        can_register_new_account: true,
                    })),
                )))
            });
            client.expect_issuer().return_const(IssuerRegistration::new_mock());
            client
        };
        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Pid {
            purpose: PidIssuancePurpose::Enrollment,
            session_state: SessionState::IssuanceAuthorized {
                preview_attestations: Some(vec_nonempty![AttestationPresentation::new_mock()]),
                protocol_state: pid_issuer,
            },
        }));

        let error = wallet
            .accept_issuance(PIN.clone())
            .await
            .expect_err("Accepting PID issuance should have resulted in an error");

        assert_matches!(
            error,
            IssuanceError::Instruction(InstructionError::AccountRevoked(AccountRevokedData {
                revocation_reason: RevocationReason::AdminRequest,
                can_register_new_account: true
            }))
        );
        // After an AdminRequest revocation, the wallet remains registered, but the session is removed.
        assert!(wallet.has_registration());
        assert!(!wallet.is_locked());
        assert!(wallet.session.is_none());
    }
}
