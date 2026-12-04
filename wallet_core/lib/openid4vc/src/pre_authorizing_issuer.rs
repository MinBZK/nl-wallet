//! Pre-Authorized Code wrapper around the Issuance Phase [`Issuer`].
//!
//! [`PreAuthorizingIssuer`] creates Credential Offers containing a Pre-Authorized Code, for deployments that have
//! already determined what to issue to the holder before the wallet contacts the [`Issuer`], e.g. after a disclosure.
//! The wallet redeems that code at the `/token` endpoint of the inner [`Issuer`]. Deployments that do the Authorization
//! Code grant instead use an [`AuthorizingIssuer`](crate::authorizing_issuer::AuthorizingIssuer).

use std::sync::Arc;

use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;

use crate::credential_offer::CredentialOffer;
use crate::issuable_document::IssuableDocument;
use crate::issuer::AuthCodeIssued;
use crate::issuer::Grant;
use crate::issuer::IssuableDocumentError;
use crate::issuer::IssuanceData;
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
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::sync::Arc;

    use oauth::metadata::oauth_metadata::GrantType;

    use super::PreAuthorizingIssuer;
    use crate::server_state::MemorySessionStore;
    use crate::test::setup_mock_issuer;

    #[tokio::test]
    async fn new_enables_pre_authorized_code_grant() {
        let (issuer, _, _, _, _) = setup_mock_issuer(
            "https://example.com/".parse().unwrap(),
            NonZeroUsize::MIN,
            Arc::new(MemorySessionStore::default()),
        );

        let pre_authorizing_issuer = PreAuthorizingIssuer::new(issuer);

        assert_eq!(
            pre_authorizing_issuer
                .issuer()
                .oauth_metadata()
                .oauth_metadata
                .grant_types_supported,
            vec![GrantType::PreAuthorizedCode]
        );
    }
}
