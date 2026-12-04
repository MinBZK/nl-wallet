use std::cell::RefCell;
use std::num::NonZeroU8;

use attestation_data::credential_payload::CredentialContents;
use attestation_types::credential_format::Format;
use jwt::nonce::Nonce;
use language_tags::LanguageTag;
use nonempty_collections::IntoNonEmptyIterator;
use serde::Deserialize;
use serde::Serialize;
use url::Url;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use wscd::payload::wia::WiaDisclosure;
use wscd::wia::WiaClient;
use wscd::wia::mock::MockWiaClient;

use super::AcceptIssuanceTrustAnchors;
use super::AuthorizationSession;
use super::CredentialSelection;
use super::IssuanceDiscovery;
use super::IssuanceDiscoveryParameters;
use super::IssuanceFlow;
use super::IssuanceSession;
use super::OfferedCredentialMetadata;
use super::OfferedCredentialPreview;
use super::WalletIssuanceError;
use super::credential::CredentialWithMetadata;
use super::issuer_registration::IssuerRegistration;
use crate::token::CredentialPreview;

/// A [`WiaClient`] that records the challenge it was given, delegating the actual WIA issuance to a
/// [`MockWiaClient`].
#[derive(Default)]
pub struct RecordingWiaClient {
    pub received_challenge: RefCell<Option<Option<Nonce>>>,
}

impl WiaClient for RecordingWiaClient {
    type Error = <MockWiaClient as WiaClient>::Error;

    async fn issue_wia(&self, aud: String, challenge: Option<Nonce>) -> Result<WiaDisclosure, Self::Error> {
        *self.received_challenge.borrow_mut() = Some(challenge.clone());
        MockWiaClient::new().issue_wia(aud, challenge).await
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MockAuthorizationSessionData {
    pub auth_url: Url,
    pub state: String,
}

mockall::mock! {
    #[derive(Debug)]
    pub IssuanceDiscovery {
        pub fn start_sync<'a>(
            &self,
            selection: CredentialSelection<'a>,
        ) -> Result<IssuanceFlow<MockAuthorizationSession, MockIssuanceSession>, WalletIssuanceError>;

        pub fn start_authorization_code_flow_sync<'a>(&self, selection: CredentialSelection<'a>) -> Result<MockAuthorizationSession, WalletIssuanceError>;

        pub fn start_pre_authorized_code_flow_sync<'a>(&self, selection: CredentialSelection<'a>) -> Result<MockIssuanceSession, WalletIssuanceError>;

        pub fn restore_authorization_session_sync(&self, data: MockAuthorizationSessionData) -> MockAuthorizationSession;
    }
}

impl IssuanceDiscovery for MockIssuanceDiscovery {
    type Authorization = MockAuthorizationSession;
    type Issuance = MockIssuanceSession;

    async fn start<'a, W>(
        &self,
        common_parameters: IssuanceDiscoveryParameters<'a, W>,
        _ui_language: LanguageTag,
        _client_id: String,
        _redirect_uri: Url,
    ) -> Result<IssuanceFlow<Self::Authorization, Self::Issuance>, WalletIssuanceError>
    where
        W: WiaClient,
    {
        self.start_sync(common_parameters.selection)
    }

    async fn start_authorization_code_flow<'a, W>(
        &self,
        common_parameters: IssuanceDiscoveryParameters<'a, W>,
        _client_id: String,
        _redirect_uri: Url,
    ) -> Result<Self::Authorization, WalletIssuanceError>
    where
        W: WiaClient,
    {
        self.start_authorization_code_flow_sync(common_parameters.selection)
    }

    async fn start_pre_authorized_code_flow<'a, W>(
        &self,
        common_parameters: IssuanceDiscoveryParameters<'a, W>,
        _ui_language: LanguageTag,
    ) -> Result<Self::Issuance, WalletIssuanceError>
    where
        W: WiaClient,
    {
        self.start_pre_authorized_code_flow_sync(common_parameters.selection)
    }

    fn restore_authorization_session(
        &self,
        data: <Self::Authorization as AuthorizationSession>::Persisted,
    ) -> Self::Authorization {
        self.restore_authorization_session_sync(data)
    }
}

mockall::mock! {
    #[derive(Debug)]
    pub AuthorizationSession {
        pub fn get_auth_url(&self) -> &Url;
        pub fn get_state(&self) -> &str;
        pub fn start_issuance_sync(&self) -> Result<MockIssuanceSession, WalletIssuanceError>;
    }
}

impl AuthorizationSession for MockAuthorizationSession {
    type Issuance = MockIssuanceSession;
    type Persisted = MockAuthorizationSessionData;

    fn auth_url(&self) -> &Url {
        self.get_auth_url()
    }

    fn state(&self) -> &str {
        self.get_state()
    }

    fn persist(&self) -> Self::Persisted {
        MockAuthorizationSessionData {
            auth_url: self.get_auth_url().clone(),
            state: self.get_state().to_string(),
        }
    }

    async fn start_issuance(
        self,
        _received_redirect_uri: &Url,
        _wia_client: &impl WiaClient,
    ) -> Result<Self::Issuance, WalletIssuanceError> {
        self.start_issuance_sync()
    }
}

/// Helper type that allows `mockall` to return references from a mocked method. `None` represents a session without
/// previews.
pub struct MockIssuanceSessionCredentialPreviews(
    Option<VecNonEmpty<(Format, CredentialContents, OfferedCredentialMetadata)>>,
);

impl MockIssuanceSessionCredentialPreviews {
    pub fn none() -> Self {
        Self(None)
    }
}

impl From<VecNonEmpty<(CredentialPreview, OfferedCredentialMetadata)>> for MockIssuanceSessionCredentialPreviews {
    fn from(value: VecNonEmpty<(CredentialPreview, OfferedCredentialMetadata)>) -> Self {
        Self(Some(
            value
                .into_nonempty_iter()
                .map(|(preview, metadata)| (preview.format, preview.credential_payload, metadata))
                .collect(),
        ))
    }
}

mockall::mock! {
    #[derive(Debug)]
    pub IssuanceSession {
        pub fn accept(
            &self,
            max_copy_count: NonZeroU8,
        ) -> Result<VecNonEmpty<CredentialWithMetadata>, WalletIssuanceError>;

        pub fn credential_previews(&self) -> &MockIssuanceSessionCredentialPreviews;

        pub fn issuer(&self) -> &IssuerRegistration;
    }
}

impl IssuanceSession for MockIssuanceSession {
    async fn accept_issuance<'a, W, G>(
        &mut self,
        max_copy_count: NonZeroU8,
        _trust_anchors: AcceptIssuanceTrustAnchors<'a>,
        _wscd: &W,
        _time: &G,
    ) -> Result<VecNonEmpty<CredentialWithMetadata>, WalletIssuanceError> {
        self.accept(max_copy_count)
    }

    fn credential_previews(&self) -> Option<impl NonEmptyIterator<Item = OfferedCredentialPreview<'_>>> {
        let MockIssuanceSessionCredentialPreviews(inner) = self.credential_previews();

        inner.as_ref().map(|inner| {
            inner
                .nonempty_iter()
                .map(|(format, credential_payload, metadata)| OfferedCredentialPreview {
                    format: *format,
                    credential_payload,
                    metadata,
                })
        })
    }

    fn issuer_registration(&self) -> &IssuerRegistration {
        self.issuer()
    }
}
