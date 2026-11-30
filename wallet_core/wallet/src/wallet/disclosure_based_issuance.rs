use std::sync::Arc;

use attestation_data::organization::Organization;
use error_category::ErrorCategory;
use error_category::sentry_capture_error;
use http_utils::client::TlsPinningConfig;
use language_tags::LanguageTag;
use oauth::errors::RemoteErrorCode;
use openid4vc::credential_offer::OPENID4VCI_CREDENTIAL_OFFER_URL_SCHEME;
use openid4vc::disclosure_session::DisclosureClient;
use openid4vc::disclosure_session::DisclosureSession;
use openid4vc::disclosure_session::VpClientError;
use openid4vc::disclosure_session::VpMessageClientError;
use openid4vc::errors::PostAuthResponseErrorCode;
use openid4vc::wallet_issuance::CredentialSelection;
use openid4vc::wallet_issuance::IssuanceDiscovery;
use openid4vc::wallet_issuance::IssuanceDiscoveryParameters;
use openid4vc::wallet_issuance::WalletIssuanceError;
use platform_support::attested_key::AttestedKeyHolder;
use tracing::info;
use tracing::instrument;
use update_policy_model::update_policy::VersionState;
use utils::vec_at_least::VecNonEmpty;
use wallet_configuration::wallet_config::WalletConfiguration;

use super::DisclosureError;
use super::IssuanceContinueResult;
use super::IssuanceError;
use super::Wallet;
use super::disclosure::RedirectUriPurpose;
use crate::account_provider::AccountProviderClient;
use crate::attestation::AttestationPresentation;
use crate::errors::UpdatePolicyError;
use crate::pin::key::Pin;
use crate::repository::Repository;
use crate::repository::UpdateableRepository;
use crate::storage::Storage;
use crate::wallet::CheckPreconditionsError;
use crate::wallet::Session;

#[derive(Debug, thiserror::Error, ErrorCategory)]
#[category(defer)]
pub enum DisclosureBasedIssuanceError {
    #[error("preconditions failed: {0}")]
    CheckPreconditions(#[from] CheckPreconditionsError),

    #[error("disclosure failed: {0}")]
    Disclosure(#[from] DisclosureError),

    #[error("issuance failed: {0}")]
    Issuance(#[source] IssuanceError),

    #[error("issuing credentials for review failed: {0}")]
    IssuanceForReview(#[source] IssuanceError),

    #[error("missing redirect URI from verifier response")]
    #[category(critical)]
    MissingRedirectUri(Box<Organization>),

    #[error("unexpected scheme: expected '{OPENID4VCI_CREDENTIAL_OFFER_URL_SCHEME}', found '{0}'")]
    #[category(critical)]
    UnexpectedScheme(String, Box<Organization>),
}

#[derive(Debug)]
pub enum DisclosureBasedIssuanceResult {
    /// The issuer accepted the disclosure but has nothing to issue.
    NoIssuableAttestations,

    /// Previews of the attestations on offer, to be accepted with [`Wallet::accept_issuance`].
    Previews(VecNonEmpty<AttestationPresentation>),

    /// The issued attestations of an issuer that does not provide previews, to be reviewed and stored with
    /// [`Wallet::commit_issued_credentials`].
    IssuedForReview(VecNonEmpty<AttestationPresentation>),
}

// This method requires the caller to be aware which flow it is in: ordinary disclosure
// (in which case it should call accept_disclosure()), or disclosure based issuance.
// Calling this method in a non-disclosure based issuance setting will result in an error.
// Alternatively, we could have made accept_disclosure() return an enum, containing either
// the redirect URI (in case of ordinary disclosure), or a `Vec<Attestation>`.
// However, the `flutter_api` already knows which flow it is in anyway, because it displays
// different things to the user in each flow. So keeping this a distinct method is more
// pragmatic.
impl<CR, UR, S, AKH, APC, CID, DCC, CPC, SLC> Wallet<CR, UR, S, AKH, APC, CID, DCC, CPC, SLC>
where
    CR: Repository<Arc<WalletConfiguration>>,
    UR: UpdateableRepository<VersionState, TlsPinningConfig, Error = UpdatePolicyError>,
    S: Storage,
    AKH: AttestedKeyHolder,
    APC: AccountProviderClient,
    CID: IssuanceDiscovery,
    DCC: DisclosureClient,
{
    #[instrument(skip_all)]
    #[sentry_capture_error]
    pub async fn continue_disclosure_based_issuance(
        &mut self,
        selected_indices: &[usize],
        pin: Pin,
        ui_language: LanguageTag,
    ) -> Result<DisclosureBasedIssuanceResult, DisclosureBasedIssuanceError> {
        info!("Continuing disclosure based issuance");

        let (attested_key, registration_data, config) = self.check_instruction_preconditions().await?;

        info!("Checking if a disclosure session is present");
        let session = match self.session.take() {
            Some(Session::Disclosure(session)) => session,
            other => {
                self.session = other;
                return Err(DisclosureBasedIssuanceError::Disclosure(DisclosureError::SessionState));
            }
        };

        let organization = Box::new(session.protocol_state.organization().clone());

        let redirect_uri = match self
            .perform_disclosure(
                session,
                selected_indices,
                pin.clone(),
                RedirectUriPurpose::Issuance,
                (
                    Arc::clone(&attested_key),
                    registration_data.clone(),
                    Arc::clone(&config),
                ),
            )
            .await
        {
            Ok(Some(redirect_uri)) if redirect_uri.scheme() == OPENID4VCI_CREDENTIAL_OFFER_URL_SCHEME => redirect_uri,

            Ok(Some(redirect_uri)) => Err(DisclosureBasedIssuanceError::UnexpectedScheme(
                redirect_uri.scheme().to_string(),
                organization.clone(),
            ))?,

            Ok(None) => Err(DisclosureBasedIssuanceError::MissingRedirectUri(organization.clone()))?,

            // Check if the issuer has any attestations to issue.
            Err(DisclosureError::VpClient(VpClientError::Request(VpMessageClientError::AuthPostResponse(err))))
                if err.error_response.error
                    == RemoteErrorCode::Known(PostAuthResponseErrorCode::NoIssuableAttestations) =>
            {
                return Ok(DisclosureBasedIssuanceResult::NoIssuableAttestations);
            }

            Err(err) => Err(err)?,
        };

        let issuance_session = self
            .issuance_discovery
            .start_pre_authorized_code_flow(
                IssuanceDiscoveryParameters {
                    offer_uri: &redirect_uri,
                    selection: CredentialSelection::All,
                    wia_client: &self.new_remote_wia_client(attested_key, &registration_data, &config),
                    wrpac_trust_anchors: config.wrpac_trust_anchors(),
                    wrprc_trust_anchors: config.wrprc_trust_anchors(),
                },
                ui_language,
            )
            .await
            .map_err(|e| convert_and_enrich_error(e, &organization))?;

        let result = self
            .prepare_issuance_acceptance(
                issuance_session,
                None, // we're not doing PID issuance
            )
            .await
            .map_err(DisclosureBasedIssuanceError::Issuance)?;

        match result {
            IssuanceContinueResult::Previews(previews) => Ok(DisclosureBasedIssuanceResult::Previews(previews)),
            // Without previews, the user has nothing to review before issuance, so the PIN that was just used for the
            // disclosure is reused to issue the attestations for review. As the disclosure cannot be repeated, this
            // cannot be retried, so the issuance session is removed on an error. That way, every error after the
            // disclosure leaves the wallet without a session.
            IssuanceContinueResult::NoPreviews { .. } => {
                let attestations = self
                    .issue_credentials_for_review(pin)
                    .await
                    .inspect_err(|_| self.session = None)
                    .map_err(DisclosureBasedIssuanceError::IssuanceForReview)?;

                Ok(DisclosureBasedIssuanceResult::IssuedForReview(attestations))
            }
        }
    }
}

fn convert_and_enrich_error(error: WalletIssuanceError, organization: &Organization) -> DisclosureBasedIssuanceError {
    match error {
        WalletIssuanceError::MissingCredentialOfferQuery
        | WalletIssuanceError::CredentialOfferDeserialization(_)
        | WalletIssuanceError::CredentialOfferUnknownGrants(_)
        | WalletIssuanceError::AuthorizationCodeNotSupported
        | WalletIssuanceError::CredentialOfferTxCodeUnsupported => {
            DisclosureBasedIssuanceError::Issuance(IssuanceError::IssuerServer {
                error,
                organization: Box::new(organization.clone()),
            })
        }
        other => DisclosureBasedIssuanceError::Issuance(IssuanceError::IssuanceSession(other)),
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::num::NonZeroU8;
    use std::sync::LazyLock;

    use attestation_data::disclosure_type::DisclosureType;
    use attestation_data::organization::Organization;
    use attestation_data::validity::ValidityWindow;
    use attestation_types::credential_format::Format;
    use crypto::mock_remote::MockRemoteEcdsaKey;
    use crypto::server_keys::generate::Ca;
    use indexmap::IndexMap;
    use itertools::Itertools;
    use language_tags::LanguageTag;
    use mdoc::holder::disclosure::PartialMdoc;
    use oauth::errors::BoxedErrorWithCode;
    use oauth::errors::ErrorResponse;
    use oauth::errors::ErrorWithCode;
    use openid4vc::credential_offer::CredentialOffer;
    use openid4vc::credential_offer::CredentialOfferContainer;
    use openid4vc::disclosure_session;
    use openid4vc::disclosure_session::DataDisclosed;
    use openid4vc::disclosure_session::VpClientError;
    use openid4vc::disclosure_session::VpSessionError;
    use openid4vc::disclosure_session::mock::MockDisclosureSession;
    use openid4vc::errors::PostAuthResponseErrorCode;
    use openid4vc::errors::RemoteDisclosureErrorResponse;
    use openid4vc::verifier::PostAuthResponseError;
    use openid4vc::wallet_issuance::WalletIssuanceError;
    use openid4vc::wallet_issuance::credential::IssuedCredentialMetadata;
    use openid4vc::wallet_issuance::issuer_registration::IssuerRegistration;
    use openid4vc::wallet_issuance::mock::MockAuthorizationSession;
    use openid4vc::wallet_issuance::mock::MockIssuanceSession;
    use openid4vc::wallet_issuance::mock::MockIssuanceSessionCredentialPreviews;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::Generate;
    use rstest::rstest;
    use sd_jwt_vc_metadata::VerifiedTypeMetadataDocuments;
    use utils::generator::mock::MockTimeGenerator;
    use utils::vec_nonempty;
    use uuid::Uuid;

    use super::super::DisclosureBasedIssuanceError;
    use super::super::Session;
    use super::super::disclosure::DisclosureError;
    use super::super::disclosure::RedirectUriPurpose;
    use super::super::disclosure::WalletDisclosureSession;
    use super::super::disclosure_based_issuance::DisclosureBasedIssuanceResult;
    use super::super::issuance::IssuanceError;
    use super::super::issuance::SessionState;
    use super::super::issuance::WalletIssuanceSession;
    use super::super::test::WalletDeviceVendor;
    use super::super::test::create_example_pid_preview_data;
    use super::super::test::create_example_pid_sd_jwt;
    use crate::Pin;
    use crate::attestation::AttestationPresentation;
    use crate::storage::ChangePinData;
    use crate::storage::DisclosableAttestation;
    use crate::storage::InstructionData;
    use crate::storage::PartialAttestation;
    use crate::storage::StoredAttestation;
    use crate::storage::StoredAttestationCopy;
    use crate::storage::StoredAttestationMetadata;
    use crate::storage::WithKeyIdentifier;
    use crate::wallet::test::TestWalletMockStorage;
    use crate::wallet::test::create_example_pid_mdoc;
    use crate::wallet::test::mock_issuance_session;

    static DEFAULT_UI_LANGUAGE: LazyLock<LanguageTag> = LazyLock::new(|| "tlh".parse().unwrap());

    static PIN: LazyLock<Pin> = LazyLock::new(|| "051097".into());

    fn setup_wallet_disclosure_session(requested_format: Format) -> WalletDisclosureSession<MockDisclosureSession> {
        let mut disclosure_session = MockDisclosureSession::new();
        disclosure_session
            .expect_organization()
            .return_const(Organization::new_mock());

        let disclosable_attestation = match requested_format {
            Format::MsoMdoc => {
                let ca = Ca::generate_issuer_mock_ca().unwrap();
                let mdoc_key = MockRemoteEcdsaKey::new("mdoc_key".to_string(), SigningKey::generate());
                let partial_mdoc = Box::new(PartialMdoc::new_mock_with_ca_and_key(&ca, &mdoc_key));

                DisclosableAttestation::new(
                    Uuid::new_v4(),
                    WithKeyIdentifier {
                        key_identifier: mdoc_key.identifier,
                        data: PartialAttestation::MsoMdoc(partial_mdoc),
                    },
                    AttestationPresentation::new_mock(),
                )
            }
            Format::SdJwt => {
                let (sd_jwt, _) = create_example_pid_sd_jwt();
                let unsigned_presentation = sd_jwt.into_sd_jwt().into_presentation_builder().finish();

                DisclosableAttestation::new(
                    Uuid::new_v4(),
                    WithKeyIdentifier {
                        key_identifier: "sd_jwt_key".to_string(),
                        data: PartialAttestation::SdJwt(Box::new(unsigned_presentation)),
                    },
                    AttestationPresentation::new_mock(),
                )
            }
        };

        WalletDisclosureSession::new_proposal(
            RedirectUriPurpose::Issuance,
            DisclosureType::Regular,
            IndexMap::from([("id".try_into().unwrap(), vec_nonempty![disclosable_attestation])]),
            disclosure_session,
        )
    }

    #[rstest]
    #[tokio::test]
    async fn test_wallet_continue_disclosure_based_issuance(
        #[values(Format::MsoMdoc, Format::SdJwt)] requested_format: Format,
    ) {
        // Prepare a registered and unlocked wallet with an active disclosure session.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Setup wallet disclosure state
        let credential_offer_url = CredentialOfferContainer::new_offer(CredentialOffer::new_pre_authorized(
            "https://issuer.example.com".parse().unwrap(),
            vec_nonempty!["config_id".to_string().into()].into(),
            "123".to_string().into(),
        ))
        .to_credential_offer_url();

        let mut disclosure_session = setup_wallet_disclosure_session(requested_format);
        disclosure_session
            .protocol_state
            .expect_disclose()
            .return_once(|_| Ok(Some(credential_offer_url)));
        wallet.session = Some(Session::Disclosure(disclosure_session));

        // Setup wallet issuance state
        let (credential_preview, metadata) =
            create_example_pid_preview_data(&MockTimeGenerator::default(), Format::MsoMdoc);
        wallet
            .issuance_discovery
            .expect_start_pre_authorized_code_flow_sync()
            .return_once(move |_selection| {
                let mut issuance_session = MockIssuanceSession::new();

                issuance_session
                    .expect_credential_previews()
                    .return_const(vec_nonempty![(credential_preview, metadata)].into());

                issuance_session
                    .expect_issuer()
                    .return_const(IssuerRegistration::new_mock());

                Ok(issuance_session)
            });

        wallet
            .mut_storage()
            .expect_fetch_data::<ChangePinData>()
            .returning(|| Ok(None));

        wallet
            .mut_storage()
            .expect_increment_attestation_copies_usage_count()
            .times(1)
            .return_once(|_| Ok(()));

        wallet
            .mut_storage()
            .expect_log_disclosure_event()
            .times(1)
            .returning(|_, _, _, _, _| Ok(()));

        wallet
            .mut_storage()
            .expect_fetch_recent_wallet_events()
            .returning(move || Ok(vec![]));

        let (mdoc, credential_metadata) = create_example_pid_mdoc(&SigningKey::generate());
        let stored_attestation_copy = StoredAttestationCopy::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            ValidityWindow::new_valid_mock(),
            WithKeyIdentifier {
                key_identifier: "mdoc_key_id".to_string(),
                data: StoredAttestation::MsoMdoc(mdoc),
            },
            StoredAttestationMetadata::CredentialMetadata(credential_metadata),
            None,
            IssuerRegistration::new_mock(),
        );

        let expectation_attestation_copy = stored_attestation_copy.clone();
        wallet
            .mut_storage()
            .expect_fetch_unique_attestations_by_credential_kinds()
            .times(1)
            .returning(move |_| Ok(vec![expectation_attestation_copy.clone()]));

        // Accept disclosure based issuance
        let result = wallet
            .continue_disclosure_based_issuance(&[0], PIN.clone(), DEFAULT_UI_LANGUAGE.clone())
            .await
            .expect("continuing disclosure based issuance should not have resulted in an error");

        assert_matches!(result, DisclosureBasedIssuanceResult::Previews(_));
    }

    #[derive(thiserror::Error, Debug)]
    #[error("mock error")]
    pub struct MockError;

    impl ErrorWithCode for MockError {
        type ErrorCode = PostAuthResponseErrorCode;

        fn error_code(&self) -> Self::ErrorCode {
            PostAuthResponseErrorCode::NoIssuableAttestations
        }
    }

    #[tokio::test]
    async fn test_wallet_continue_disclosure_based_issuance_no_attestations() {
        // Prepare a registered and unlocked wallet with an active disclosure session.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Setup a disclosure based issuance session returning an error that means there are no attestations to offer.
        let mut disclosure_session = setup_wallet_disclosure_session(Format::SdJwt);
        disclosure_session.protocol_state.expect_disclose().return_once(|_| {
            Err((
                Box::new(MockDisclosureSession::new()),
                disclosure_session::DisclosureError::new(
                    DataDisclosed::Disclosed,
                    VpSessionError::Client(VpClientError::Request(
                        RemoteDisclosureErrorResponse {
                            error_response: ErrorResponse::<PostAuthResponseErrorCode>::from(
                                PostAuthResponseError::HandlingDisclosureResult(BoxedErrorWithCode::new(MockError)),
                            )
                            .into(),
                            redirect_uri: None,
                        }
                        .into(),
                    )),
                ),
            ))
        });
        wallet.session = Some(Session::Disclosure(disclosure_session));

        wallet
            .mut_storage()
            .expect_fetch_data::<ChangePinData>()
            .returning(|| Ok(None));

        wallet
            .mut_storage()
            .expect_increment_attestation_copies_usage_count()
            .times(1)
            .return_once(|_| Ok(()));

        wallet
            .mut_storage()
            .expect_log_disclosure_event()
            .times(1)
            .returning(|_, _, _, _, _| Ok(()));

        wallet
            .mut_storage()
            .expect_fetch_recent_wallet_events()
            .returning(move || Ok(vec![]));

        let result = wallet
            .continue_disclosure_based_issuance(&[0], PIN.clone(), DEFAULT_UI_LANGUAGE.clone())
            .await
            .expect("continuing disclosure based issuance should not have resulted in an error");

        assert_matches!(result, DisclosureBasedIssuanceResult::NoIssuableAttestations);
    }

    /// Prepares a registered and unlocked wallet with an active disclosure session, for which the verifier redirects to
    /// a credential offer of `issuance_session`.
    async fn wallet_for_disclosure_based_issuance(issuance_session: MockIssuanceSession) -> TestWalletMockStorage {
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        // Setup wallet disclosure state
        let credential_offer_url = CredentialOfferContainer::new_offer(CredentialOffer::new_pre_authorized(
            "https://issuer.example.com".parse().unwrap(),
            vec_nonempty!["config_id".to_string().into()].into(),
            "123".to_string().into(),
        ))
        .to_credential_offer_url();

        let mut disclosure_session = setup_wallet_disclosure_session(Format::SdJwt);
        disclosure_session
            .protocol_state
            .expect_disclose()
            .return_once(|_| Ok(Some(credential_offer_url)));
        wallet.session = Some(Session::Disclosure(disclosure_session));

        wallet
            .issuance_discovery
            .expect_start_pre_authorized_code_flow_sync()
            .return_once(|_selection| Ok(issuance_session));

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

        wallet
            .mut_storage()
            .expect_increment_attestation_copies_usage_count()
            .times(1)
            .return_once(|_| Ok(()));

        wallet
            .mut_storage()
            .expect_log_disclosure_event()
            .times(1)
            .returning(|_, _, _, _, _| Ok(()));

        wallet
            .mut_storage()
            .expect_fetch_recent_wallet_events()
            .returning(move || Ok(vec![]));

        wallet
    }

    #[tokio::test]
    async fn test_wallet_continue_disclosure_based_issuance_without_previews() {
        // Setup wallet issuance state with an issuer that does not provide previews, which issues an SD-JWT PID.
        let (sd_jwt, normalized_metadata) = create_example_pid_sd_jwt();
        let issued_attestation = WithKeyIdentifier {
            key_identifier: "key_id".to_string(),
            data: StoredAttestation::SdJwt(sd_jwt),
        };
        let issued_metadata = IssuedCredentialMetadata::TypeMetadata {
            verified: VerifiedTypeMetadataDocuments::nl_pid_example(),
            normalized: normalized_metadata,
        };
        let (mut issuance_session, expected_attestations) =
            mock_issuance_session([(issued_attestation, issued_metadata)], Some(NonZeroU8::MAX));
        issuance_session
            .expect_credential_previews()
            .return_const(MockIssuanceSessionCredentialPreviews::none());

        let mut wallet = wallet_for_disclosure_based_issuance(issuance_session).await;

        // Have the storage contain no attestations that the issued attestation renews.
        wallet
            .mut_storage()
            .expect_fetch_unique_attestations_by_credential_kinds()
            .times(1)
            .returning(|_| Ok(vec![]));

        // The issued attestation should not be stored yet (no expectation for `insert_credentials()`).
        let result = wallet
            .continue_disclosure_based_issuance(&[0], PIN.clone(), DEFAULT_UI_LANGUAGE.clone())
            .await
            .expect("continuing disclosure based issuance without previews should succeed");

        let DisclosureBasedIssuanceResult::IssuedForReview(attestations) = result else {
            panic!("expected attestations issued for review, got: {result:?}");
        };
        assert_eq!(
            attestations
                .iter()
                .map(|attestation| &attestation.attestation_type)
                .collect_vec(),
            expected_attestations
                .iter()
                .map(|attestation| &attestation.attestation_type)
                .collect_vec()
        );

        // The issued attestation can be committed from the issuance session.
        assert_matches!(
            wallet.session,
            Some(Session::Issuance(WalletIssuanceSession::GenericReceived { .. }))
        );
    }

    #[tokio::test]
    async fn test_wallet_continue_disclosure_based_issuance_error_wrong_redirect_uri_purpose() {
        // Prepare a registered and unlocked wallet with an active disclosure session.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        let mut disclosure_session = setup_wallet_disclosure_session(Format::SdJwt);
        disclosure_session.redirect_uri_purpose = RedirectUriPurpose::Browser;
        wallet.session = Some(Session::Disclosure(disclosure_session));

        let error = wallet
            .continue_disclosure_based_issuance(&[0], PIN.clone(), DEFAULT_UI_LANGUAGE.clone())
            .await
            .expect_err("continuing disclosure based issuance should have resulted in an error");

        assert_matches!(
            error,
            DisclosureBasedIssuanceError::Disclosure(DisclosureError::UnexpectedRedirectUriPurpose {
                expected: RedirectUriPurpose::Browser,
                found: RedirectUriPurpose::Issuance,
            })
        );
    }

    #[tokio::test]
    async fn test_wallet_continue_disclosure_based_issuance_error_session_state() {
        // Prepare a registered and unlocked wallet with an active issuance session instead of a disclosure session.
        let mut wallet = TestWalletMockStorage::new_registered_and_unlocked(WalletDeviceVendor::Apple).await;

        wallet.session = Some(Session::Issuance(WalletIssuanceSession::Generic {
            session_state: SessionState::AuthorizationStarted {
                authorization_session: MockAuthorizationSession::new(),
            },
        }));

        let error = wallet
            .continue_disclosure_based_issuance(&[0], PIN.clone(), DEFAULT_UI_LANGUAGE.clone())
            .await
            .expect_err("continuing disclosure based issuance should have resulted in an error");

        assert_matches!(
            error,
            DisclosureBasedIssuanceError::Disclosure(DisclosureError::SessionState)
        );

        // The issuance session should be left intact.
        assert_matches!(
            wallet.session,
            Some(Session::Issuance(WalletIssuanceSession::Generic {
                session_state: SessionState::AuthorizationStarted { .. },
            }))
        );
    }

    #[tokio::test]
    async fn test_wallet_continue_disclosure_based_issuance_without_previews_error_issuer() {
        // Have an issuer that does not provide previews return an error upon accepting.
        let mut issuance_session = MockIssuanceSession::new();
        issuance_session
            .expect_credential_previews()
            .return_const(MockIssuanceSessionCredentialPreviews::none());
        issuance_session
            .expect_issuer()
            .return_const(IssuerRegistration::new_mock());
        issuance_session
            .expect_accept()
            .return_once(|_| Err(WalletIssuanceError::PublicKeyMismatch));

        let mut wallet = wallet_for_disclosure_based_issuance(issuance_session).await;

        let error = wallet
            .continue_disclosure_based_issuance(&[0], PIN.clone(), DEFAULT_UI_LANGUAGE.clone())
            .await
            .expect_err("continuing disclosure based issuance should have resulted in an error");

        assert_matches!(
            error,
            DisclosureBasedIssuanceError::IssuanceForReview(IssuanceError::IssuerServer { .. })
        );

        // As issuing cannot be retried, the issuance session should be removed.
        assert!(wallet.session.is_none());
    }
}
