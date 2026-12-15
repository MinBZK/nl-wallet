use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use issuer_common::IssuanceServerPreAuthorizingIssuer;
use openid4vc::issuable_document::IssuableDocument;
use openid4vc::pre_authorizing_issuer::CredentialOfferType;
use openid4vc::pre_authorizing_issuer::PreAuthorizedSessionError;
use openid4vc::transaction_code::TransactionCodeParameters;
use serde::Deserialize;
use serde::Serialize;
use serde_with::skip_serializing_none;
use url::Url;
use utils::vec_at_least::VecNonEmpty;

#[derive(Debug, thiserror::Error)]
pub enum OfferError {
    #[error("could not create Pre-Authorized credential offer: {0}")]
    PreAuthorizedSession(#[source] PreAuthorizedSessionError),
}

impl axum::response::IntoResponse for OfferError {
    fn into_response(self) -> axum::response::Response {
        let status = match self {
            OfferError::PreAuthorizedSession(PreAuthorizedSessionError::IssuableDocument(_)) => StatusCode::BAD_REQUEST,
            OfferError::PreAuthorizedSession(PreAuthorizedSessionError::SessionStore(_)) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, self.to_string()).into_response()
    }
}

struct ApplicationState {
    pre_authorizing_issuer: Arc<IssuanceServerPreAuthorizingIssuer>,
}

pub fn create_offer_router(pre_authorizing_issuer: Arc<IssuanceServerPreAuthorizingIssuer>) -> Router {
    Router::new()
        .route("/offer", post(offer))
        .with_state(Arc::new(ApplicationState { pre_authorizing_issuer }))
}

#[skip_serializing_none]
#[derive(Serialize, Deserialize)]
pub struct OfferRequest {
    pub documents: VecNonEmpty<IssuableDocument>,
    pub transaction_code: Option<TransactionCodeParameters>,
}

#[derive(Serialize, Deserialize)]
pub struct OfferResponse {
    pub credential_offer_url: Url,
}

/// Accepts a list of issuable documents, creates a pre-authorized issuance session, and returns
/// the resulting `openid-credential-offer://` URL to be shown to the user.
async fn offer(
    State(state): State<Arc<ApplicationState>>,
    Json(request): Json<OfferRequest>,
) -> Result<Json<OfferResponse>, OfferError> {
    // Because the Credential Offer may be rendered as a QR code, keep its serialization as small as possible by
    // generating an offer that is by reference.
    let credential_offer_container = state
        .pre_authorizing_issuer
        .new_session(
            request.documents,
            CredentialOfferType::ByReference,
            request.transaction_code,
        )
        .await
        .map_err(OfferError::PreAuthorizedSession)?;

    let credential_offer_url = credential_offer_container.to_credential_offer_url();
    Ok(Json(OfferResponse { credential_offer_url }))
}
