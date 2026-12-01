//! Pre-Authorized Code wrapper around the Issuance Phase [`Issuer`].
//!
//! [`PreAuthorizingIssuer`] creates Credential Offers containing a Pre-Authorized Code, for deployments that have
//! already determined what to issue to the holder before the wallet contacts the [`Issuer`], e.g. after a disclosure.
//! The wallet redeems that code at the `/token` endpoint of the inner [`Issuer`]. Deployments that do the Authorization
//! Code grant instead use an [`AuthorizingIssuer`](crate::authorizing_issuer::AuthorizingIssuer).

use std::sync::Arc;

use nonempty_collections::IntoNonEmptyIterator;
use oauth::token::AuthorizationCode;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;

use crate::credential_offer::CredentialOffer;
use crate::issuable_document::IssuableDocument;
use crate::issuer::AuthCodeIssued;
use crate::issuer::Grant;
use crate::issuer::IssuableDocumentError;
use crate::issuer::IssuanceData;
use crate::issuer::IssuanceError;
use crate::issuer::Issuer;
use crate::server_state::SessionStore;
use crate::server_state::SessionStoreError;

#[derive(Debug, thiserror::Error)]
pub enum PreAuthorizedSessionError {
    #[error("issuable document is not valid: {0}")]
    IssuableDocument(#[source] IssuableDocumentError),

    #[error("failed to store new session: {0}")]
    SessionStore(#[source] SessionStoreError),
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
    /// [`CredentialOffer`] that can be presented to the wallet.
    pub async fn new_preauthorized_session(
        &self,
        issuable_documents: VecNonEmpty<IssuableDocument>,
    ) -> Result<CredentialOffer, PreAuthorizedSessionError> {
        let credential_ids_and_documents = self
            .issuer
            .validate_issuable_documents(issuable_documents)
            .map_err(PreAuthorizedSessionError::IssuableDocument)?;

        let config_ids = credential_ids_and_documents
            .nonempty_iter()
            .map(|(config_id, _document)| config_id)
            .cloned()
            .collect();

        let token = self
            .issuer
            .write_auth_code_issued_session(AuthCodeIssued {
                grant: Grant::PreAuthorizedCode,
                credential_ids_and_documents,
            })
            .await
            .map_err(PreAuthorizedSessionError::SessionStore)?;

        let credential_offer =
            CredentialOffer::new_pre_authorized(self.issuer.issuer_identifier().clone(), config_ids, token.into());

        Ok(credential_offer)
    }

    /// Generate a by-value Credential Offer for an existing Pre-Authorized session, which is identified by its
    /// [`AuthorizationCode`]. Requesting a Credential Offer for an Authorization Code session will result in an error.
    ///
    /// Note that this is exposed as a HTTP endpoint in `openid4vc_server`, which places the Pre-Authorized Code in the
    /// path of the URL. Depending on how this application is deployed, this may have security implications. However, as
    /// the Issuer is currently not production-grade software, this is not an issue for now.
    pub async fn credential_offer(&self, code: AuthorizationCode) -> Result<CredentialOffer, IssuanceError> {
        let session = self.issuer.get_session::<AuthCodeIssued>(code.clone()).await?;

        if !matches!(session.session_data().grant, Grant::PreAuthorizedCode) {
            return Err(IssuanceError::UnknownSession(code));
        }

        let config_ids = session
            .state
            .data
            .credential_ids_and_documents
            .into_nonempty_iter()
            .map(|(config_id, _document)| config_id)
            .collect();

        let credential_offer =
            CredentialOffer::new_pre_authorized(self.issuer.metadata().credential_issuer.clone(), config_ids, code);

        Ok(credential_offer)
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::collections::HashSet;
    use std::num::NonZeroUsize;
    use std::sync::Arc;

    use oauth::metadata::oauth_metadata::GrantType;
    use oauth::token::AuthorizationCode;
    use p256::ecdsa::SigningKey;
    use utils::generator::TimeGenerator;

    use super::PreAuthorizingIssuer;
    use crate::issuer::AuthCodeIssued;
    use crate::issuer::AuthRequestValues;
    use crate::issuer::Grant;
    use crate::issuer::IssuanceData;
    use crate::issuer::IssuanceError;
    use crate::nonce::memory_store::MemoryNonceStore;
    use crate::server_state::MemorySessionStore;
    use crate::test::MockObtainingStatusListService;
    use crate::test::mock_issuable_documents;
    use crate::test::setup_mock_issuer;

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

    #[tokio::test]
    async fn test_credential_offer() {
        let pre_authorizing_issuer = setup_mock_pre_authorizing_issuer();

        let inciting_credential_offer = pre_authorizing_issuer
            .new_preauthorized_session(mock_issuable_documents(NonZeroUsize::MIN))
            .await
            .unwrap();

        // Extract the Authorization Code from this inciting Credential Offer.
        let pre_authorized_code = inciting_credential_offer
            .grants
            .as_ref()
            .and_then(|grants| grants.pre_authorized_code.as_ref())
            .expect("generated inciting Credential Offer should contain Pre-Authorized grant")
            .pre_authorized_code
            .clone();

        // Generate a full Credential Offer for this issuance session and validate its contents.
        let credential_offer = pre_authorizing_issuer
            .credential_offer(pre_authorized_code.clone())
            .await
            .expect("generating full Pre-Authorized Credential Offer should succeed");

        assert_eq!(credential_offer, inciting_credential_offer);
    }

    #[tokio::test]
    async fn test_credential_offer_error_unknown_session_wrong_code() {
        let pre_authorizing_issuer = setup_mock_pre_authorizing_issuer();

        let error = pre_authorizing_issuer
            .credential_offer("12345".to_string().into())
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
            .credential_offer(code.clone())
            .await
            .expect_err("generating full Pre-Authorized Credential Offer should fail");

        assert_matches!(error, IssuanceError::UnknownSession(unknown_code) if unknown_code == code);
    }
}
