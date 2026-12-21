//! Pre-Authorized Code wrapper around the Issuance Phase [`Issuer`].
//!
//! [`PreAuthorizingIssuer`] creates Credential Offers containing a Pre-Authorized Code, for deployments that have
//! already determined what to issue to the holder before the wallet contacts the [`Issuer`], e.g. after a disclosure.
//! The wallet redeems that code at the `/token` endpoint of the inner [`Issuer`]. Deployments that do the Authorization
//! Code grant instead use an [`AuthorizingIssuer`](crate::authorizing_issuer::AuthorizingIssuer).

use std::sync::Arc;

use language_tags::LanguageTag;
use nonempty_collections::IntoNonEmptyIterator;
use oauth::token::AuthorizationCode;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;

use crate::credential_offer::CredentialOffer;
use crate::credential_offer::CredentialOfferContainer;
use crate::issuable_document::IssuableDocument;
use crate::issuer::AuthCodeIssued;
use crate::issuer::CREDENTIAL_OFFER_ENDPOINT_PATH;
use crate::issuer::Grant;
use crate::issuer::IssuableDocumentError;
use crate::issuer::IssuanceData;
use crate::issuer::IssuanceError;
use crate::issuer::Issuer;
use crate::issuer::TransactionCodeState;
use crate::server_state::SessionStore;
use crate::server_state::SessionStoreError;
use crate::transaction_code::TransactionCodeParameters;

#[derive(Debug, thiserror::Error)]
pub enum PreAuthorizedSessionError {
    #[error("issuable document is not valid: {0}")]
    IssuableDocument(#[source] IssuableDocumentError),

    #[error("failed to store new session: {0}")]
    SessionStore(#[source] SessionStoreError),
}

/// Describes the two types of initial Credential Offers, as defined by OpenID4VCI:
///
/// - A by-value Credential Offer, which embeds all of the Credential Offer parameters directly, encoded in JSON.
/// - A by-reference Credential Offer, which only contains a URL from whence the Wallet can fetch the full Credential
///   Offer in JSON format.
#[derive(Debug, Clone, Copy)]
pub enum CredentialOfferType {
    ByValue,
    ByReference,
}

/// Pre-Authorized Code wrapper around an Issuance Phase [`Issuer`].
pub struct PreAuthorizingIssuer<K, L, S, N> {
    issuer: Arc<Issuer<K, L, S, N>>,
}

impl<K, L, S, N> PreAuthorizingIssuer<K, L, S, N> {
    /// Wrap the [`Issuer`], which enables the Pre-Authorized Code grant in its OAuth metadata.
    pub fn new(mut issuer: Issuer<K, L, S, N>) -> Self {
        issuer.enable_pre_authorized_code_grant();

        Self {
            issuer: Arc::new(issuer),
        }
    }

    pub fn issuer(&self) -> &Arc<Issuer<K, L, S, N>> {
        &self.issuer
    }
}

impl<K, L, S, N> PreAuthorizingIssuer<K, L, S, N>
where
    S: SessionStore<IssuanceData>,
{
    /// Create and store a new Pre-Authorized session, based on a collection of [`IssuableDocument`]s and return a
    /// Credential Offer that can be presented to the Wallet. This offer can be either by value or by reference, which
    /// is indicated by providing [`CredentialOfferType`].
    pub async fn new_session(
        &self,
        issuable_documents: VecNonEmpty<IssuableDocument>,
        offer_type: CredentialOfferType,
        transaction_code_parameters: Option<TransactionCodeParameters>,
    ) -> Result<CredentialOfferContainer, PreAuthorizedSessionError> {
        let credential_ids_and_documents = self
            .issuer
            .validate_issuable_documents(issuable_documents)
            .map_err(PreAuthorizedSessionError::IssuableDocument)?;

        // In case the Full Credential offer needs to be generated, collect the Credential Configuration IDs and
        // potential Transaction Code details to be included in the offer at this point.
        let config_ids = credential_ids_and_documents
            .nonempty_iter()
            .map(|(config_id, _document)| config_id.clone())
            .collect();
        let tx_code = transaction_code_parameters
            .as_ref()
            .map(|parameters| parameters.to_pre_auth_transaction_code(None));

        let token = self
            .issuer
            .write_auth_code_issued_session(AuthCodeIssued {
                grant: Grant::PreAuthorizedCode(transaction_code_parameters.map(TransactionCodeState::new)),
                credential_ids_and_documents,
            })
            .await
            .map_err(PreAuthorizedSessionError::SessionStore)?;

        let credential_offer = match offer_type {
            CredentialOfferType::ByValue => {
                let credential_offer = CredentialOffer::new_pre_authorized(
                    self.issuer.issuer_identifier().clone(),
                    config_ids,
                    token.into(),
                    tx_code,
                );

                CredentialOfferContainer::new_offer(credential_offer)
            }
            CredentialOfferType::ByReference => {
                let uri = self
                    .issuer
                    .metadata()
                    .credential_issuer
                    .as_issuer_url()
                    .join_issuer_url(&format!("/issuance/{CREDENTIAL_OFFER_ENDPOINT_PATH}/{token}"));

                CredentialOfferContainer::new_uri(uri)
            }
        };

        Ok(credential_offer)
    }

    /// Generate a by-value Credential Offer for an existing Pre-Authorized session, which is identified by its
    /// [`AuthorizationCode`]. Requesting a Credential Offer for an Authorization Code session will result in an error.
    ///
    /// Note that this is exposed as a HTTP endpoint in `openid4vc_server`, which places the Pre-Authorized Code in the
    /// path of the URL. Depending on how this application is deployed, this may have security implications. However, as
    /// the Issuer is currently not production-grade software, this is not an issue for now.
    pub async fn credential_offer(
        &self,
        code: AuthorizationCode,
        language: Option<&LanguageTag>,
    ) -> Result<CredentialOffer, IssuanceError> {
        let session = self.issuer.get_session::<AuthCodeIssued>(code.clone()).await?;

        let Grant::PreAuthorizedCode(tx_code_state) = &session.session_data().grant else {
            return Err(IssuanceError::UnknownSession(code));
        };

        let tx_code = tx_code_state
            .as_ref()
            .map(|state| state.parameters.to_pre_auth_transaction_code(language));
        let config_ids = session
            .state
            .data
            .credential_ids_and_documents
            .into_nonempty_iter()
            .map(|(config_id, _document)| config_id)
            .collect();

        let credential_offer = CredentialOffer::new_pre_authorized(
            self.issuer.metadata().credential_issuer.clone(),
            config_ids,
            code,
            tx_code,
        );

        Ok(credential_offer)
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::collections::HashSet;
    use std::num::NonZeroUsize;
    use std::sync::Arc;

    use attestation_types::credential_format::Format;
    use language_tags::LanguageTag;
    use oauth::metadata::oauth_metadata::GrantType;
    use oauth::token::AuthorizationCode;
    use p256::ecdsa::SigningKey;
    use rstest::rstest;
    use utils::generator::TimeGenerator;
    use utils::vec_nonempty;

    use super::CredentialOfferType;
    use super::PreAuthorizingIssuer;
    use crate::credential_offer::CredentialOfferContainer;
    use crate::issuer::AuthCodeIssued;
    use crate::issuer::AuthRequestValues;
    use crate::issuer::CREDENTIAL_OFFER_ENDPOINT_PATH;
    use crate::issuer::Grant;
    use crate::issuer::IssuanceData;
    use crate::issuer::IssuanceError;
    use crate::nonce::memory_store::MemoryNonceStore;
    use crate::server_state::MemorySessionStore;
    use crate::test::MOCK_ATTESTATION_TYPES;
    use crate::test::MockObtainingStatusListService;
    use crate::test::mock_issuable_documents;
    use crate::test::setup_mock_issuer;
    use crate::transaction_code::TransactionCodeParameters;

    fn setup_mock_pre_authorizing_issuer() -> PreAuthorizingIssuer<
        SigningKey,
        MockObtainingStatusListService,
        MemorySessionStore<IssuanceData, TimeGenerator>,
        MemoryNonceStore,
    > {
        let (issuer, _issuer_trust_anchors, _wptl_ca, _crl_verifier, _registration_certificate) = setup_mock_issuer(
            "https://example.com/".parse().unwrap(),
            NonZeroUsize::MIN,
            Arc::new(MemorySessionStore::default()),
        );

        PreAuthorizingIssuer::new(issuer)
    }

    #[tokio::test]
    async fn new_enables_pre_authorized_code_grant() {
        let pre_authorizing_issuer = setup_mock_pre_authorizing_issuer();

        assert_eq!(
            pre_authorizing_issuer
                .issuer()
                .oauth_metadata()
                .oauth_metadata
                .grant_types_supported,
            vec![GrantType::PreAuthorizedCode]
        );
    }

    #[rstest]
    #[tokio::test]
    async fn test_credential_offer(
        #[values(
            /// by_value
            CredentialOfferType::ByValue,
            /// by_reference
            CredentialOfferType::ByReference,
        )]
        offer_type: CredentialOfferType,
        #[values(
            /// without_transaction_code
            false,
            /// with_transaction_code
            true,
        )]
        with_transaction_code: bool,
        #[values(
            /// no_language
            false,
            /// english_language
            true,
        )]
        has_accept_language: bool,
    ) {
        // Create a new Pre-Authorized issuance session, with either a by-value or by-reference inciting Credential
        // Offer, that would be presented to the Wallet.
        let pre_authorizing_issuer = setup_mock_pre_authorizing_issuer();

        let inciting_credential_offer_container = pre_authorizing_issuer
            .new_session(
                mock_issuable_documents(NonZeroUsize::MIN),
                offer_type,
                with_transaction_code.then(TransactionCodeParameters::new_mock),
            )
            .await
            .unwrap();

        // Extract the Authorization Code from this inciting Credential Offer. If this offer was by-reference, this
        // means taking the last path element from the embedded URL.
        let pre_authorized_code = match &inciting_credential_offer_container {
            CredentialOfferContainer::CredentialOffer(offer) => {
                assert_matches!(offer_type, CredentialOfferType::ByValue);

                let pre_authorized = offer
                    .grants
                    .as_ref()
                    .and_then(|grants| grants.pre_authorized_code.as_ref())
                    .expect("generated inciting Credential Offer should contain Pre-Authorized grant");

                if with_transaction_code {
                    assert!(pre_authorized.tx_code.is_some());
                } else {
                    assert!(pre_authorized.tx_code.is_none());
                }

                pre_authorized.pre_authorized_code.clone()
            }
            CredentialOfferContainer::CredentialOfferUri(uri) => {
                let pre_authorized_code = uri.as_url().path_segments().unwrap().next_back().unwrap();
                assert_eq!(
                    uri.as_url().as_str(),
                    format!("https://example.com/issuance/{CREDENTIAL_OFFER_ENDPOINT_PATH}/{pre_authorized_code}")
                );

                pre_authorized_code.to_string().into()
            }
        };

        // Generate a full Credential Offer for this issuance session and validate its contents.
        let language = has_accept_language.then(|| LanguageTag::parse("en").unwrap());
        let credential_offer = pre_authorizing_issuer
            .credential_offer(pre_authorized_code.clone(), language.as_ref())
            .await
            .expect("generating full Pre-Authorized Credential Offer should succeed");

        if let CredentialOfferContainer::CredentialOffer(offer) = &inciting_credential_offer_container {
            // If the inciting Credential Offer was by value, it should be equal to the fetched offer, unless the offer
            // contains a Transaction Code and was fetched using an `Accept-Language` header. In that case, the offer
            // contents should differ.
            if with_transaction_code && has_accept_language {
                assert_ne!(credential_offer, **offer);
            } else {
                assert_eq!(credential_offer, **offer);
            }
        }

        assert_eq!(
            credential_offer.credential_issuer,
            *pre_authorizing_issuer.issuer().issuer_identifier()
        );
        assert_eq!(
            credential_offer.credential_configuration_ids,
            vec_nonempty![format!("{}_{}", MOCK_ATTESTATION_TYPES[0], Format::SdJwt).into()].into()
        );

        let pre_authorized = credential_offer
            .grants
            .and_then(|grants| grants.pre_authorized_code)
            .expect("generated Credential Offer should contain Pre-Authorized grant");

        assert_eq!(pre_authorized.pre_authorized_code, pre_authorized_code);
        assert!(pre_authorized.authorization_server.is_none());

        if with_transaction_code {
            assert!(pre_authorized.tx_code.is_some());
        } else {
            assert!(pre_authorized.tx_code.is_none());
        }
    }

    #[tokio::test]
    async fn test_credential_offer_error_unknown_session_wrong_code() {
        let pre_authorizing_issuer = setup_mock_pre_authorizing_issuer();

        let error = pre_authorizing_issuer
            .credential_offer("12345".to_string().into(), None)
            .await
            .expect_err("generating full Pre-Authorized Credential Offer should fail");

        assert_matches!(error, IssuanceError::UnknownSession(unknown_code) if unknown_code.as_ref() == "12345");
    }

    #[tokio::test]
    async fn test_credential_offer_error_unknown_session_authorization_code() {
        // Generating a full Pre-Authorized Credential Offer for an Authorization Code session should result in an
        // error that the session is unknown.
        let pre_authorizing_issuer = setup_mock_pre_authorizing_issuer();

        let credential_ids_and_documents = pre_authorizing_issuer
            .issuer
            .validate_issuable_documents(mock_issuable_documents(NonZeroUsize::MIN))
            .unwrap();

        let token = pre_authorizing_issuer
            .issuer
            .write_auth_code_issued_session(AuthCodeIssued {
                grant: Grant::AuthorizationCode(AuthRequestValues::new(
                    "client_id".to_string(),
                    "https://example.com".parse().unwrap(),
                    "code_challenge".to_string(),
                    HashSet::new(),
                )),
                credential_ids_and_documents,
            })
            .await
            .unwrap();

        let code = AuthorizationCode::from(token);
        let error = pre_authorizing_issuer
            .credential_offer(code.clone(), None)
            .await
            .expect_err("generating full Pre-Authorized Credential Offer should fail");

        assert_matches!(error, IssuanceError::UnknownSession(unknown_code) if unknown_code == code);
    }
}
