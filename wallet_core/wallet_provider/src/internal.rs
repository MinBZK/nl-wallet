use std::collections::HashSet;
use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::Path;
use axum::extract::State;
use axum::response::IntoResponse;
use axum::response::NoContent;
use axum::response::Response;
use chrono::DateTime;
use chrono::Utc;
use http::StatusCode;
use readable_identifier::ReadableIdentifierParseError;
use serde::Deserialize;
use serde::Serialize;
use tracing::warn;
use utils::generator::Generator;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use wallet_provider_domain::model::wallet_user::RecoveryCode;
use wallet_provider_domain::model::wallet_user::WalletId;
#[cfg(feature = "test_internal_ui")]
use wallet_provider_domain::model::wallet_user::WalletUserIsRevoked;
use wallet_provider_service::revocation::RevocationError as RevocationServiceError;

use crate::router_state::RouterState;

#[derive(OpenApi)]
#[openapi(info(title = "Internal API"))]
struct ApiDoc;

#[derive(Debug, thiserror::Error)]
pub enum RevocationError {
    #[error("revocation service error: {0}")]
    RevocationService(#[from] RevocationServiceError),

    #[error("error parsing revocation code: {0}")]
    RevocationCodeParsing(#[from] ReadableIdentifierParseError),
}

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
struct NotFoundResponse {
    missing_wallet_ids: HashSet<WalletId>,
}

impl IntoResponse for RevocationError {
    fn into_response(self) -> Response {
        warn!("error result: {:?}", self);
        match self {
            Self::RevocationService(RevocationServiceError::RevocationCodeNotFound(_))
            | Self::RevocationService(RevocationServiceError::RecoveryCodeNotFound(_)) => {
                StatusCode::NOT_FOUND.into_response()
            }
            Self::RevocationService(RevocationServiceError::WalletIdsNotFound(missing_wallet_ids)) => {
                (StatusCode::NOT_FOUND, Json(NotFoundResponse { missing_wallet_ids })).into_response()
            }
            Self::RevocationService(
                RevocationServiceError::Storage(_)
                | RevocationServiceError::Flag(_)
                | RevocationServiceError::WiaRevocation(_)
                | RevocationServiceError::RevocationCodeEncryption(_)
                | RevocationServiceError::AuditLog(_),
            ) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            Self::RevocationCodeParsing(
                ReadableIdentifierParseError::InsufficientCharacters
                | ReadableIdentifierParseError::ExcessCharacters
                | ReadableIdentifierParseError::InvalidCharacter(_),
            ) => StatusCode::BAD_REQUEST.into_response(),
        }
    }
}

#[utoipa::path(
    post,
    path = "/revoke-wallets-by-id/",
    request_body(
        content = Vec<WalletId>,
        content_type = "application/json",
    ),
    responses(
        (status = OK, description = "Successfully revoked the provided wallet IDs."),
        (status = NOT_FOUND, body = NotFoundResponse, description = "One or more wallet IDs were not found."),
    )
)]
async fn revoke_wallets_by_id<GRC, PIC, T>(
    State(router_state): State<Arc<RouterState<GRC, PIC, T>>>,
    Json(wallet_ids): Json<HashSet<WalletId>>,
) -> Result<(), RevocationError>
where
    GRC: Send + Sync + 'static,
    PIC: Send + Sync + 'static,
    T: Generator<DateTime<Utc>> + Send + Sync + 'static,
{
    Ok(wallet_provider_service::revocation::revoke_wallets_by_wallet_id(
        &wallet_ids,
        &router_state.user_state,
        &router_state.generators,
        &router_state.audit_log,
    )
    .await?)
}

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct RevokeByRevocationCodeResponse {
    revoked_at: DateTime<Utc>,
}

#[utoipa::path(
    post,
    path = "/revoke-wallet-by-revocation-code/",
    request_body(
        content = String,
        content_type = "application/json",
        example = json!("C20C-KF0R-D32B-A5E3-2X"),
    ),
    responses(
        (status = OK, body = RevokeByRevocationCodeResponse, description = "Successfully revoked the wallet."),
        (status = NOT_FOUND, description = "No wallet found for the provided revocation code.")
    )
)]
async fn revoke_wallet_by_revocation_code<GRC, PIC, T>(
    State(router_state): State<Arc<RouterState<GRC, PIC, T>>>,
    Json(revocation_code): Json<String>,
) -> Result<Json<RevokeByRevocationCodeResponse>, RevocationError>
where
    GRC: Send + Sync + 'static,
    PIC: Send + Sync + 'static,
    T: Generator<DateTime<Utc>> + Send + Sync + 'static,
{
    let revocation_code = revocation_code.parse()?;

    let revoked_at = wallet_provider_service::revocation::revoke_wallet_by_revocation_code(
        revocation_code,
        &router_state.account_server.keys.revocation_code_key_identifier,
        &router_state.user_state,
        &router_state.generators,
        &router_state.audit_log,
    )
    .await?;

    Ok(Json(RevokeByRevocationCodeResponse { revoked_at }))
}

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct RevokeByRecoveryCodeResponse {
    found_wallet_count: u64,
}

#[utoipa::path(
    post,
    path = "/revoke-wallet-by-recovery-code/",
    request_body(
        content = RecoveryCode,
        content_type = "application/json",
    ),
    responses(
        (status = OK, body = RevokeByRecoveryCodeResponse, description = "Successfully revoked the wallets."),
    )
)]
async fn revoke_wallets_by_recovery_code<GRC, PIC, T>(
    State(router_state): State<Arc<RouterState<GRC, PIC, T>>>,
    Json(recovery_code): Json<RecoveryCode>,
) -> Result<Json<RevokeByRecoveryCodeResponse>, RevocationError>
where
    GRC: Send + Sync + 'static,
    PIC: Send + Sync + 'static,
    T: Generator<DateTime<Utc>> + Send + Sync + 'static,
{
    let found_wallet_count = wallet_provider_service::revocation::revoke_wallets_by_recovery_code(
        &recovery_code,
        &router_state.user_state,
        &router_state.generators,
        &router_state.audit_log,
    )
    .await?;

    Ok(Json(RevokeByRecoveryCodeResponse { found_wallet_count }))
}

#[utoipa::path(
    post,
    path = "/revoke-solution/",
    responses(
        (status = OK, description = "Successfully revoked wallet solution."),
    )
)]
async fn revoke_solution<GRC, PIC, T>(
    State(router_state): State<Arc<RouterState<GRC, PIC, T>>>,
) -> Result<(), RevocationError>
where
    GRC: Send + Sync + 'static,
    PIC: Send + Sync + 'static,
    T: Generator<DateTime<Utc>> + Send + Sync + 'static,
{
    Ok(wallet_provider_service::revocation::revoke_solution(&router_state.user_state, &router_state.audit_log).await?)
}

#[cfg(feature = "test_internal_ui")]
#[utoipa::path(
    post,
    path = "/restore-solution/",
    responses(
        (status = OK, description = "Successfully restored solution."),
    )
)]
async fn restore_solution<GRC, PIC, T>(
    State(router_state): State<Arc<RouterState<GRC, PIC, T>>>,
) -> Result<(), RevocationError>
where
    GRC: Send + Sync + 'static,
    PIC: Send + Sync + 'static,
    T: Generator<DateTime<Utc>> + Send + Sync + 'static,
{
    Ok(wallet_provider_service::revocation::restore_solution(&router_state.user_state).await?)
}

#[cfg(feature = "test_internal_ui")]
#[utoipa::path(
    get,
    path = "/wallet/",
    responses(
        (
            status = OK,
            body = Vec<WalletUserIsRevoked>,
            description = "Successfully listed the registered wallets.",
        ),
    )
)]
async fn list_wallets<GRC, PIC, T>(
    State(router_state): State<Arc<RouterState<GRC, PIC, T>>>,
) -> Result<Json<Vec<WalletUserIsRevoked>>, RevocationError>
where
    GRC: Send + Sync + 'static,
    PIC: Send + Sync + 'static,
    T: Generator<DateTime<Utc>> + Send + Sync + 'static,
{
    Ok(Json(
        wallet_provider_service::revocation::list_wallets(&router_state.user_state)
            .await?
            .into_iter()
            .map(|w| WalletUserIsRevoked {
                wallet_id: w.wallet_id,
                recovery_code: w.recovery_code,
                state: w.state,
                revocation_registration: w.revocation_registration,
                can_register_new_wallet: w.can_register_new_wallet,
            })
            .collect(),
    ))
}

#[utoipa::path(
    get,
    path = "/deny-list/",
    responses(
        (
            status = OK,
            body = Vec<RecoveryCode>,
            description = "Successfully listed the denied recovery codes.",
        ),
    )
)]
async fn list_denied_recovery_codes<GRC, PIC, T>(
    State(router_state): State<Arc<RouterState<GRC, PIC, T>>>,
) -> Result<Json<Vec<RecoveryCode>>, RevocationError>
where
    GRC: Send + Sync + 'static,
    PIC: Send + Sync + 'static,
    T: Generator<DateTime<Utc>> + Send + Sync + 'static,
{
    Ok(Json(
        wallet_provider_service::revocation::list_denied_recovery_codes(&router_state.user_state).await?,
    ))
}

#[utoipa::path(
    delete,
    path = "/deny-list/{recovery-code}",
    params(
         (
             "recovery-code" = RecoveryCode,
             Path,
             description = "The recovery code to remove from the deny list.",
         ),
    ),
    responses(
        (
            status = NO_CONTENT,
            description = "Successfully removed recovery code from the deny list.",
        ),
        (
            status = NOT_FOUND,
            description = "The recovery code was not on the deny list.",
        ),
    )
)]
async fn remove_denied_recovery_code<GRC, PIC, T>(
    State(router_state): State<Arc<RouterState<GRC, PIC, T>>>,
    Path(recovery_code): Path<RecoveryCode>,
) -> Result<NoContent, RevocationError>
where
    GRC: Send + Sync + 'static,
    PIC: Send + Sync + 'static,
    T: Generator<DateTime<Utc>> + Send + Sync + 'static,
{
    wallet_provider_service::revocation::remove_denied_recovery_code(&router_state.user_state, &recovery_code).await?;

    Ok(NoContent)
}

pub fn internal_router<GRC, PIC, T>(
    state: Arc<RouterState<GRC, PIC, T>>,
    revoke_solution_enabled: bool,
) -> (Router, utoipa::openapi::OpenApi)
where
    PIC: Send + Sync + 'static,
    GRC: Send + Sync + 'static,
    T: Generator<DateTime<Utc>> + Send + Sync + 'static,
{
    let mut router = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .routes(routes!(revoke_wallets_by_id))
        .routes(routes!(revoke_wallet_by_revocation_code))
        .routes(routes!(revoke_wallets_by_recovery_code))
        .routes(routes!(list_denied_recovery_codes))
        .routes(routes!(remove_denied_recovery_code));

    if revoke_solution_enabled {
        router = router.routes(routes!(revoke_solution));
    }

    #[cfg(feature = "test_internal_ui")]
    let router = router.routes(routes!(list_wallets)).routes(routes!(restore_solution));

    let router = router.with_state(state);

    router.split_for_parts()
}

#[cfg(test)]
mod tests {
    use std::io;

    use axum::body::to_bytes;
    use axum::response::IntoResponse;
    use hsm::service::HsmError;
    use http::StatusCode;
    use http::header;
    use readable_identifier::ReadableIdentifierParseError;
    use rstest::rstest;
    use serde_json::Value;
    use serde_json::json;
    use wallet_provider_domain::repository::PersistenceError;

    use super::RevocationError;
    use super::RevocationServiceError;

    #[rstest]
    #[case::unknown_revocation_code(
        RevocationServiceError::RevocationCodeNotFound("0123456789ABCDEFGH".to_string()).into(),
        StatusCode::NOT_FOUND,
        None
    )]
    #[case::unknown_recovery_code(
        RevocationServiceError::RecoveryCodeNotFound("recovery-code".to_string().into()).into(),
        StatusCode::NOT_FOUND,
        None
    )]
    #[case::unknown_wallet_ids(
        RevocationServiceError::WalletIdsNotFound(["missing-wallet".to_string().into()].into()).into(),
        StatusCode::NOT_FOUND,
        Some(json!({ "missing_wallet_ids": ["missing-wallet"] }))
    )]
    #[case::storage(
        RevocationServiceError::Storage(PersistenceError::NoRowsUpdated).into(),
        StatusCode::INTERNAL_SERVER_ERROR,
        None
    )]
    #[case::flag(
        RevocationServiceError::Flag(io::Error::other("flag update failed").into()).into(),
        StatusCode::INTERNAL_SERVER_ERROR,
        None
    )]
    #[case::wia_revocation(
        RevocationServiceError::WiaRevocation(io::Error::other("WIA revocation failed").into()).into(),
        StatusCode::INTERNAL_SERVER_ERROR,
        None
    )]
    #[case::revocation_code_encryption(
        RevocationServiceError::RevocationCodeEncryption(HsmError::KeyNotFound("mac-key".to_string())).into(),
        StatusCode::INTERNAL_SERVER_ERROR,
        None
    )]
    #[case::audit_log(
        RevocationServiceError::AuditLog(io::Error::other("audit write failed").into()).into(),
        StatusCode::INTERNAL_SERVER_ERROR,
        None
    )]
    #[case::insufficient_characters(
        ReadableIdentifierParseError::InsufficientCharacters.into(),
        StatusCode::BAD_REQUEST,
        None
    )]
    #[case::excess_characters(
        ReadableIdentifierParseError::ExcessCharacters.into(),
        StatusCode::BAD_REQUEST,
        None
    )]
    #[case::invalid_character(
        ReadableIdentifierParseError::InvalidCharacter('!').into(),
        StatusCode::BAD_REQUEST,
        None
    )]
    #[tokio::test]
    async fn revocation_error_into_response(
        #[case] error: RevocationError,
        #[case] expected_status: StatusCode,
        #[case] expected_body: Option<Value>,
    ) {
        let response = error.into_response();

        // Verify status code
        assert_eq!(response.status(), expected_status);

        // Verify body is json if there is a body
        if expected_body.is_some() {
            assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        }

        // Verify body matches expected_body
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        match expected_body {
            Some(expected) => {
                assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), expected);
            }
            None => assert!(body.is_empty()),
        }
    }
}
