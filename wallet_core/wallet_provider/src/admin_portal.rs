use std::sync::Arc;

use audit_log::model::DbAuditLog;
use audit_log::repository::PostgresAuditLogRepository;
use axum::Json;
use axum::Router;
use axum::extract::FromRequestParts;
use axum::extract::Path;
use axum::extract::Query;
use axum::extract::Request;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use axum::http::request::Parts;
use axum::middleware;
use axum::middleware::Next;
use axum::response::IntoResponse;
use axum::response::Redirect;
use axum::response::Response;
use axum::routing::get;
use axum::routing::post;
use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::Cookie;
use axum_extra::extract::cookie::SameSite;
use chrono::DateTime;
use chrono::Utc;
use cookie::CookieBuilder;
use cookie::time::Duration;
use http::HeaderName;
use http_utils::reqwest::ReqwestTrustAnchor;
use http_utils::reqwest::tls_pinned_client_builder;
use http_utils::urls::BaseUrl;
use itertools::Itertools;
use serde::Deserialize;
use serde::Serialize;
use tower_http::set_header::SetResponseHeaderLayer;
use tracing::warn;
use url::Url;
use utils::generator::TimeGenerator;
use uuid::Uuid;
use wallet_provider_domain::model::admin_task::AdminTask;
use wallet_provider_domain::model::admin_task::ReviewVerdict;
use wallet_provider_domain::model::admin_task::TaskPayload;
use wallet_provider_domain::model::admin_task::TaskStatus;
use wallet_provider_domain::model::wallet_user::RecoveryCode;
use wallet_provider_domain::model::wallet_user::WalletId;
use wallet_provider_persistence::repositories::Repositories;
use wallet_provider_service::admin_portal::AdminPortalConfig;
use wallet_provider_service::admin_portal::AdminPortalService;
use wallet_provider_service::admin_portal::AuthenticatedSession;
use wallet_provider_service::admin_portal::LoggedInUser;
use wallet_provider_service::admin_portal::UuidV7Generator;
use wallet_provider_service::admin_portal::task::CreateTaskError;
use wallet_provider_service::admin_portal::task::ExecuteTaskError;
use wallet_provider_service::admin_portal::task::ListTasksError;
use wallet_provider_service::admin_portal::task::RetrieveTaskError;
use wallet_provider_service::admin_portal::task::ReviewTaskError;
use wallet_provider_service::admin_portal::task::TaskListViewKind;
use wallet_provider_service::admin_portal::task::WithdrawTaskError;
use wallet_provider_service::admin_portal::wallet_lookup::GetRecoveryCodeSummaryError;
use wallet_provider_service::admin_portal::wallet_lookup::GetWalletRevocationStateError;
use wallet_provider_service::admin_portal::wallet_lookup::RecoveryCodeSummary;
use wallet_provider_service::admin_portal::wallet_lookup::WalletRevocationState;

use crate::router_state::ProductionUserState;
use crate::settings::AdminPortalSettings;

/// The `__Host-Http-` prefix makes browsers reject this cookie unless it is `HttpOnly` (-http),
/// `Secure`, has `Path=/` and no `Domain`, so a sibling subdomain cannot set or overwrite it.
pub const LOGIN_COOKIE: &str = "__Host-Http-login";
pub const SESSION_ID_COOKIE: &str = "__Host-Http-sid";

/// Failure of a `/tasks` endpoint, mapped to the matching HTTP status code.
#[derive(Debug)]
enum TaskApiError {
    InvalidRequest(JsonRejection),
    Create(CreateTaskError),
    Withdraw(WithdrawTaskError),
    Review(ReviewTaskError),
    List(ListTasksError),
    Execution(ExecuteTaskError),
    Retrieve(RetrieveTaskError),
}

impl IntoResponse for TaskApiError {
    fn into_response(self) -> Response {
        warn!("task endpoint failed: {self:?}");
        let status = match self {
            // Report why the request could not be parsed, e.g. an unknown task type or invalid task parameters.
            Self::InvalidRequest(rejection) => return (StatusCode::BAD_REQUEST, rejection.body_text()).into_response(),
            // The request references wallet IDs that do not exist; this is a client error, not a missing resource.
            Self::Create(CreateTaskError::WalletIdsNotFound(_)) => StatusCode::BAD_REQUEST,
            Self::Create(CreateTaskError::RecoveryCodesNotDenied(_)) => StatusCode::NOT_FOUND,
            Self::Retrieve(RetrieveTaskError::UnAuthorized)
            | Self::Create(CreateTaskError::MissingPrivilege(_) | CreateTaskError::RevokeSolutionDisabled)
            | Self::List(ListTasksError::MissingPrivilege(_))
            | Self::Review(ReviewTaskError::MissingPrivilege(_))
            | Self::Execution(ExecuteTaskError::RevokeSolutionDisabled) => StatusCode::FORBIDDEN,
            Self::Retrieve(RetrieveTaskError::NotFound(_))
            | Self::Withdraw(WithdrawTaskError::NotFound(_))
            | Self::Review(ReviewTaskError::NotFound(_))
            | Self::Execution(ExecuteTaskError::NotFound(_)) => StatusCode::NOT_FOUND,
            Self::Withdraw(WithdrawTaskError::InvalidState)
            | Self::Review(ReviewTaskError::InvalidState)
            | Self::Execution(ExecuteTaskError::InvalidState) => StatusCode::CONFLICT,
            Self::Retrieve(RetrieveTaskError::Storage(_) | RetrieveTaskError::AuditLog(_))
            | Self::Create(CreateTaskError::Storage(_) | CreateTaskError::AuditLog(_))
            | Self::Withdraw(WithdrawTaskError::Storage(_) | WithdrawTaskError::AuditLog(_))
            | Self::Review(ReviewTaskError::Storage(_) | ReviewTaskError::AuditLog(_))
            | Self::List(ListTasksError::Storage(_) | ListTasksError::AuditLog(_))
            | Self::Execution(ExecuteTaskError::Storage(_)) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        status.into_response()
    }
}

/// Failure of a `/wallets/check` endpoint, mapped to the matching HTTP status code.
#[derive(Debug)]
enum WalletApiError {
    Check(GetWalletRevocationStateError),
    InvalidRequest(JsonRejection),
}

impl IntoResponse for WalletApiError {
    fn into_response(self) -> Response {
        warn!("wallet endpoint failed: {self:?}");
        let status = match self {
            Self::InvalidRequest(rejection) => return (StatusCode::BAD_REQUEST, rejection.body_text()).into_response(),
            Self::Check(GetWalletRevocationStateError::MissingPrivilege(_)) => StatusCode::FORBIDDEN,
            Self::Check(GetWalletRevocationStateError::NotFound(_)) => StatusCode::NOT_FOUND,
            Self::Check(GetWalletRevocationStateError::Storage(_) | GetWalletRevocationStateError::AuditLog(_)) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        status.into_response()
    }
}

/// Failure of the `/recovery-codes` endpoint, mapped to the matching HTTP status code.
#[derive(Debug)]
enum RecoveryCodeApiError {
    InvalidRequest(JsonRejection),
    Summary(GetRecoveryCodeSummaryError),
}

impl IntoResponse for RecoveryCodeApiError {
    fn into_response(self) -> Response {
        warn!("recovery code endpoint failed: {self:?}");
        let status = match self {
            Self::InvalidRequest(rejection) => return (StatusCode::BAD_REQUEST, rejection.body_text()).into_response(),
            Self::Summary(GetRecoveryCodeSummaryError::MissingPrivilege(_)) => StatusCode::FORBIDDEN,
            Self::Summary(GetRecoveryCodeSummaryError::Storage(_) | GetRecoveryCodeSummaryError::AuditLog(_)) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        status.into_response()
    }
}

pub struct AdminPortalState {
    service: AdminPortalService<Repositories, TimeGenerator, UuidV7Generator>,
    user_state: Arc<ProductionUserState>,
    public_url: BaseUrl,
    audit_log: DbAuditLog<PostgresAuditLogRepository, UuidV7Generator>,
}

impl AdminPortalState {
    pub fn try_new(
        settings: AdminPortalSettings,
        repository: Repositories,
        audit_log: DbAuditLog<PostgresAuditLogRepository, UuidV7Generator>,
        user_state: Arc<ProductionUserState>,
        revoke_solution_enabled: bool,
    ) -> Result<Self, reqwest::Error> {
        let certs = settings
            .keycloak_trust_anchors
            .into_iter()
            .map(ReqwestTrustAnchor::into_certificate);
        let client = tls_pinned_client_builder(certs).build()?;

        let service = AdminPortalService::new(
            AdminPortalConfig {
                keycloak_url: settings.keycloak_url,
                keycloak_realm: settings.keycloak_realm,
                keycloak_client_id: settings.keycloak_client_id,
                public_url: settings.public_url.clone(),
                session_ttl: settings.session_ttl,
                login_attempt_ttl: settings.login_attempt_ttl,
                revoke_solution_enabled,
            },
            client,
            repository,
            TimeGenerator,
            UuidV7Generator,
        );

        Ok(Self {
            service,
            user_state,
            public_url: settings.public_url,
            audit_log,
        })
    }

    fn frontend_url(&self, path: &str) -> Url {
        self.public_url.join(path)
    }
}

pub fn router(state: Arc<AdminPortalState>) -> Router {
    // Routes that are only reached from our own origin.
    let same_origin = Router::new()
        .route("/auth/login", get(login))
        .route("/auth/logout", get(logout))
        .route("/api/me", get(me))
        .route("/api/csrf-token", get(csrf_token))
        .nest(
            "/tasks",
            Router::new()
                .route("/", post(create_task).get(list_tasks))
                .route("/{task_id}", get(retrieve_task))
                .route("/{task_id}/withdraw", post(withdraw_task))
                .route("/{task_id}/review", post(review_task)),
        )
        .route("/wallets/check", post(check_wallet))
        .route("/recovery-codes/check", post(check_recovery_code))
        .layer(middleware::from_fn(fetch_metadata));

    // Keycloak redirects the browser here, so this is a cross-site navigation by design.
    let oidc_callback = Router::new().route("/auth/callback", get(callback));

    same_origin
        .merge(oidc_callback)
        // Admin portal responses carry personal data, secrets or session cookies: never store them in any cache.
        .layer(SetResponseHeaderLayer::if_not_present(
            CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .with_state(state)
}

/// Returns a login cookie with [code_verifier].
///
/// This binds the login session to the client's browser and prevents CSRF attacks.
/// Note that Lax is needed instead of Strict to allow cross-site navigation.
/// This is beneficial as we can separate the login cookie from the session cookie and give it a separate lifetime.
fn login_cookie(code_verifier: String, max_age: Duration) -> Cookie<'static> {
    host_http_cookie_builder((LOGIN_COOKIE, code_verifier))
        .same_site(SameSite::Lax)
        .max_age(max_age)
        .build()
}

/// Returns a session cookie with [session_id].
///
/// This is also a session cookie in the sense that it has no `max_age`, so it will only expire when the browser is
/// closed. This does not decrease the security of the system, as the session is managed conservatively server side.
fn session_cookie(session_id: String) -> Cookie<'static> {
    host_http_cookie_builder((SESSION_ID_COOKIE, session_id))
        .same_site(SameSite::Strict)
        .into()
}

fn host_http_cookie_builder<'c>(base: impl Into<Cookie<'c>>) -> CookieBuilder<'c> {
    Cookie::build(base).http_only(true).secure(true).path("/")
}

/// Redirects to the frontend's error page, so it can show the user a proper error message
/// instead of the SPA rendering a blank page or the browser rendering a raw JSON error.
fn error_redirect(state: &AdminPortalState, reason: &str) -> Response {
    let mut url = state.frontend_url("/error");
    url.query_pairs_mut().append_pair("reason", reason);

    Redirect::to(url.as_str()).into_response()
}

#[derive(Deserialize)]
struct LoginQuery {
    login_hint: Option<String>,
}

async fn login(State(state): State<Arc<AdminPortalState>>, Query(query): Query<LoginQuery>) -> Response {
    match state.service.authorization_url(query.login_hint.as_deref()).await {
        Ok((auth_url, pkce_code_verifier)) => {
            let max_age =
                Duration::seconds(i64::try_from(state.service.login_attempt_ttl().as_secs()).unwrap_or(i64::MAX));
            let cookie_jar = CookieJar::new().add(login_cookie(pkce_code_verifier.into(), max_age));
            (cookie_jar, Redirect::to(auth_url.as_str()).into_response()).into_response()
        }
        Err(error) => {
            warn!("/auth/login failed: {error}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[derive(Deserialize)]
struct CallbackQuery {
    state: Option<String>,
    code: Option<String>,
    error: Option<String>,
}

async fn callback(
    State(state): State<Arc<AdminPortalState>>,
    cookie_jar: CookieJar,
    Query(query): Query<CallbackQuery>,
) -> Response {
    let code_verifier = cookie_jar.get(LOGIN_COOKIE).map(Cookie::value);
    let session_id = cookie_jar.get(SESSION_ID_COOKIE).map(Cookie::value);

    let callback_result = state
        .service
        .handle_callback(
            session_id,
            query.state.as_deref(),
            code_verifier,
            query.code.as_deref(),
            query.error.as_deref(),
        )
        .await;

    // Remove cookie with __Host-Http attributes (otherwise it is not removed)
    let cookie_jar = cookie_jar.remove(host_http_cookie_builder(LOGIN_COOKIE));
    match callback_result {
        Ok(session_id) => {
            let cookie_jar = cookie_jar.add(session_cookie(session_id));
            let entry_url = state.frontend_url("/");

            (cookie_jar, Redirect::to(entry_url.as_str())).into_response()
        }
        Err(error) => {
            warn!("/auth/callback failed: {error}");
            (cookie_jar, error_redirect(&state, error.reason())).into_response()
        }
    }
}

async fn logout(State(state): State<Arc<AdminPortalState>>, cookie_jar: CookieJar) -> Response {
    let session_id = cookie_jar
        .get(SESSION_ID_COOKIE)
        .map(|cookie| cookie.value().to_string());
    // Remove cookie with __Host-Http attributes (otherwise it is not removed)
    let cookie_jar = cookie_jar.remove(host_http_cookie_builder(SESSION_ID_COOKIE));

    if let Some(session_id) = session_id
        && let Err(error) = state.service.end_session(&session_id).await
    {
        warn!("/auth/logout failed: {error}");
        // redirect to error page, with the session cookie removed
        return (cookie_jar, error_redirect(&state, &error.to_string())).into_response();
    }

    let redirect_url = state.frontend_url("/");
    (cookie_jar, Redirect::to(redirect_url.as_str())).into_response()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MeResponse {
    display_name: String,
    privileges: Vec<String>,
}

impl From<LoggedInUser> for MeResponse {
    fn from(
        LoggedInUser {
            display_name,
            privileges,
            ..
        }: LoggedInUser,
    ) -> Self {
        let mut privileges = privileges
            .into_iter()
            .map(|privilege| privilege.to_string())
            .collect_vec();
        privileges.sort();
        Self {
            display_name,
            privileges,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CsrfTokenResponse {
    csrf_token: String,
}

async fn me(AuthenticatedAdminUser(user): AuthenticatedAdminUser) -> Response {
    Json(MeResponse::from(user)).into_response()
}

/// Extracts the logged-in Admin Portal user from the session cookie, rejecting with `401  Unauthorized` when there is
/// no valid session. Shared by every endpoint under `/admin-portal` that requires a logged-in user.
#[derive(Debug)]
pub struct AuthenticatedAdminUser(pub LoggedInUser);

struct AuthenticatedAdminSession(AuthenticatedSession);

impl FromRequestParts<Arc<AdminPortalState>> for AuthenticatedAdminSession {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &Arc<AdminPortalState>) -> Result<Self, Self::Rejection> {
        let cookie_jar = CookieJar::from_headers(&parts.headers);

        // Retrieve the session_id from the cookie, note that we don't need to touch the cookie's `max_age`, as it is a
        // session cookie, see the documentation at `fn session_cookie`.
        let Some(session_id) = cookie_jar.get(SESSION_ID_COOKIE).map(|cookie| cookie.value()) else {
            return Err(StatusCode::UNAUTHORIZED.into_response());
        };

        match state.service.authenticated_session(session_id).await {
            Ok(Some(user)) => Ok(AuthenticatedAdminSession(user)),
            Ok(None) => Err(StatusCode::UNAUTHORIZED.into_response()),
            Err(error) => {
                warn!("session lookup failed: {error}");
                Err(StatusCode::INTERNAL_SERVER_ERROR.into_response())
            }
        }
    }
}

impl FromRequestParts<Arc<AdminPortalState>> for AuthenticatedAdminUser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &Arc<AdminPortalState>) -> Result<Self, Self::Rejection> {
        let AuthenticatedAdminSession(session) = AuthenticatedAdminSession::from_request_parts(parts, state).await?;
        Ok(Self(session.user))
    }
}

/// The request header in which task mutations must supply the session's CSRF token.
pub const CSRF_TOKEN_HEADER: HeaderName = HeaderName::from_static("x-csrf-token");

/// A logged-in user whose request explicitly supplied the session's CSRF token.
#[derive(Debug)]
struct CsrfProtectedAdminUser(LoggedInUser);

impl FromRequestParts<Arc<AdminPortalState>> for CsrfProtectedAdminUser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &Arc<AdminPortalState>) -> Result<Self, Self::Rejection> {
        let AuthenticatedAdminSession(session) = AuthenticatedAdminSession::from_request_parts(parts, state).await?;
        let valid = parts
            .headers
            .get(&CSRF_TOKEN_HEADER)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|supplied| session.csrf_token.verify(supplied));
        if !valid {
            return Err(StatusCode::FORBIDDEN.into_response());
        }
        Ok(Self(session.user))
    }
}

/// Returns the session's CSRF token.
async fn csrf_token(AuthenticatedAdminSession(session): AuthenticatedAdminSession) -> Json<CsrfTokenResponse> {
    Json(CsrfTokenResponse {
        csrf_token: session.csrf_token.into(),
    })
}

pub async fn fetch_metadata(req: Request, next: Next) -> Result<Response, StatusCode> {
    match req.headers().get("sec-fetch-site").map(AsRef::as_ref) {
        // old browser, same-origin or user originated: allowed
        None | Some(b"same-origin") | Some(b"none") => Ok(next.run(req).await),
        // same-site or cross-site: forbidden
        Some(_) => Err(StatusCode::FORBIDDEN),
    }
}

#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "test_support", derive(Serialize))]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskRequest {
    #[serde(flatten)]
    pub payload: TaskPayload,
    pub task_reason: String,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "test_support", derive(Serialize))]
#[serde(rename_all = "camelCase")]
pub struct WithdrawTaskRequest {
    pub withdrawal_comment: String,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "test_support", derive(Serialize))]
#[serde(rename_all = "camelCase")]
pub struct ReviewTaskRequest {
    pub verdict: ReviewVerdict,
    pub review_comment: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "test_support", derive(Deserialize))]
#[serde(rename_all = "camelCase")]
pub struct TaskResponse {
    pub task_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub created_by: String,
    #[serde(flatten)]
    pub payload: TaskPayload,
    pub task_reason: String,
    pub status: TaskStatus,
    pub withdrawal_comment: Option<String>,
    pub is_own_task: bool,
    pub withdrawn_at: Option<DateTime<Utc>>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub reviewed_by: Option<String>,
    pub review_comment: Option<String>,
    pub executed_at: Option<DateTime<Utc>>,
    pub execution_successful: Option<bool>,
}

impl From<(&LoggedInUser, AdminTask)> for TaskResponse {
    fn from((user, task): (&LoggedInUser, AdminTask)) -> Self {
        Self {
            task_id: task.id,
            created_at: task.created_at,
            created_by: task.created_by_display_name,
            payload: task.payload,
            task_reason: task.task_reason,
            status: task.status,
            withdrawal_comment: task.withdrawal_comment,
            is_own_task: user.user_id == task.created_by_user_id,
            withdrawn_at: task.withdrawn_at,
            reviewed_at: task.reviewed_at,
            reviewed_by: task.reviewed_by_display_name,
            review_comment: task.review_comment,
            executed_at: task.executed_at,
            execution_successful: task.execution_successful,
        }
    }
}

async fn create_task(
    State(state): State<Arc<AdminPortalState>>,
    CsrfProtectedAdminUser(user): CsrfProtectedAdminUser,
    request: Result<Json<CreateTaskRequest>, JsonRejection>,
) -> Result<impl IntoResponse, TaskApiError> {
    let Json(request) = request.map_err(TaskApiError::InvalidRequest)?;
    let task = state
        .service
        .create_task(
            &request.payload,
            &request.task_reason,
            &user,
            &state.user_state,
            &state.audit_log,
        )
        .await
        .map_err(TaskApiError::Create)?;

    Ok((StatusCode::CREATED, Json(TaskResponse::from((&user, task)))))
}

async fn withdraw_task(
    State(state): State<Arc<AdminPortalState>>,
    CsrfProtectedAdminUser(user): CsrfProtectedAdminUser,
    Path(task_id): Path<Uuid>,
    request: Result<Json<WithdrawTaskRequest>, JsonRejection>,
) -> Result<Json<TaskResponse>, TaskApiError> {
    let Json(payload) = request.map_err(TaskApiError::InvalidRequest)?;
    let task = state
        .service
        .withdraw_task(task_id, &payload.withdrawal_comment, &user, &state.audit_log)
        .await
        .map_err(TaskApiError::Withdraw)?;

    Ok(Json(TaskResponse::from((&user, task))))
}

async fn review_task(
    State(state): State<Arc<AdminPortalState>>,
    CsrfProtectedAdminUser(user): CsrfProtectedAdminUser,
    Path(task_id): Path<Uuid>,
    request: Result<Json<ReviewTaskRequest>, JsonRejection>,
) -> Result<Json<TaskResponse>, TaskApiError> {
    let Json(payload) = request.map_err(TaskApiError::InvalidRequest)?;
    let task = state
        .service
        .review_task(
            task_id,
            payload.verdict,
            &payload.review_comment,
            &user,
            &state.audit_log,
        )
        .await
        .map_err(TaskApiError::Review)?;

    let task = state
        .service
        .execute_task(task.id, &user, &state.user_state, &state.audit_log)
        .await
        .map_err(TaskApiError::Execution)?;

    Ok(Json(TaskResponse::from((&user, task))))
}

async fn retrieve_task(
    State(state): State<Arc<AdminPortalState>>,
    AuthenticatedAdminUser(user): AuthenticatedAdminUser,
    Path(task_id): Path<Uuid>,
) -> Result<Json<TaskResponse>, TaskApiError> {
    let task = state
        .service
        .retrieve_task(task_id, &user, &state.audit_log)
        .await
        .map_err(TaskApiError::Retrieve)?;

    Ok(Json(TaskResponse::from((&user, task))))
}

#[derive(Debug, Deserialize)]
struct ListTasksQuery {
    view: TaskListViewKind,
}

async fn list_tasks(
    State(state): State<Arc<AdminPortalState>>,
    AuthenticatedAdminUser(user): AuthenticatedAdminUser,
    Query(query): Query<ListTasksQuery>,
) -> Result<Json<Vec<TaskResponse>>, TaskApiError> {
    let tasks = state
        .service
        .list_tasks(query.view, &user, &state.audit_log)
        .await
        .map_err(TaskApiError::List)?;

    Ok(Json(
        tasks
            .into_iter()
            .map(|task| TaskResponse::from((&user, task)))
            .collect_vec(),
    ))
}

#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "test_support", derive(Serialize))]
#[serde(rename_all = "camelCase")]
pub struct CheckWalletRequest {
    pub wallet_id: WalletId,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "test_support", derive(Deserialize))]
#[serde(rename_all = "camelCase")]
pub struct CheckWalletResponse {
    pub status: WalletRevocationState,
}

async fn check_wallet(
    State(state): State<Arc<AdminPortalState>>,
    CsrfProtectedAdminUser(user): CsrfProtectedAdminUser,
    request: Result<Json<CheckWalletRequest>, JsonRejection>,
) -> Result<Json<CheckWalletResponse>, WalletApiError> {
    let Json(request) = request.map_err(WalletApiError::InvalidRequest)?;

    let status = state
        .service
        .get_wallet_revocation_state(&request.wallet_id, &user, &state.user_state, &state.audit_log)
        .await
        .map_err(WalletApiError::Check)?;

    Ok(Json(CheckWalletResponse { status }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "test_support", derive(Deserialize))]
#[serde(rename_all = "camelCase")]
pub enum RecoveryCodeStatus {
    // wallets exist, and the recovery_code is NOT denied
    Allowed,
    // the recovery_code is denied
    Denied,
    // no wallets exist for the recovery_code, and it is NOT denied
    NotKnown,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "test_support", derive(Deserialize))]
#[serde(rename_all = "camelCase")]
pub struct CheckRecoveryCodeResponse {
    status: RecoveryCodeStatus,
    revokable_wallet_count: usize,
    revoked_wallet_count: usize,
}

impl CheckRecoveryCodeResponse {
    pub fn status(&self) -> RecoveryCodeStatus {
        self.status
    }

    pub fn revokable_wallet_count(&self) -> usize {
        self.revokable_wallet_count
    }

    pub fn revoked_wallet_count(&self) -> usize {
        self.revoked_wallet_count
    }
}

impl From<RecoveryCodeSummary> for CheckRecoveryCodeResponse {
    fn from(summary: RecoveryCodeSummary) -> Self {
        let status = if summary.is_blocked {
            RecoveryCodeStatus::Denied
        } else if summary.wallet_count() > 0 {
            RecoveryCodeStatus::Allowed
        } else {
            RecoveryCodeStatus::NotKnown
        };

        Self {
            status,
            revokable_wallet_count: summary.revokable_wallets,
            revoked_wallet_count: summary.revoked_wallets,
        }
    }
}

#[derive(derive_more::Debug, Deserialize)]
#[cfg_attr(feature = "test_support", derive(Serialize))]
#[serde(rename_all = "camelCase")]
pub struct CheckRecoveryCodeRequest {
    #[debug("<redacted>")]
    pub recovery_code: RecoveryCode,
}

/// Check the status of a `[RecoveryCode]`, and return associated wallet counts.
/// This is implemented as a POST endpoint because a `[RecoveryCode]` is a free-form string, which is unsafe to encode
/// in a GET URL query parameters and this is a secret that should not end up in logs. Ideally we would use the recently
/// proposed HTTP QUERY method, but that is not yet widely available.
async fn check_recovery_code(
    State(state): State<Arc<AdminPortalState>>,
    CsrfProtectedAdminUser(user): CsrfProtectedAdminUser,
    request: Result<Json<CheckRecoveryCodeRequest>, JsonRejection>,
) -> Result<Json<CheckRecoveryCodeResponse>, RecoveryCodeApiError> {
    let Json(request) = request.map_err(RecoveryCodeApiError::InvalidRequest)?;
    let summary = state
        .service
        .get_recovery_code_summary(&request.recovery_code, &user, &state.user_state, &state.audit_log)
        .await
        .map_err(RecoveryCodeApiError::Summary)?;

    Ok(Json(summary.into()))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use axum::extract::rejection::MissingJsonContentType;
    use rstest::rstest;
    use utils::vec_nonempty;
    use wallet_provider_domain::model::admin_task::RevokeWalletParameters;
    use wallet_provider_domain::repository::PersistenceError;
    use wallet_provider_service::admin_portal::MissingPrivileges;
    use wallet_provider_service::admin_portal::Privilege;

    use super::*;

    #[test]
    fn me_response_uses_unprefixed_privilege_names() {
        let user = LoggedInUser {
            user_id: "user-1".to_string(),
            display_name: "User One".to_string(),
            privileges: HashSet::from([Privilege::RevokeWallet, Privilege::ShowAllTasks]),
        };

        let response = serde_json::to_value(MeResponse::from(user)).unwrap();
        assert_eq!(response["displayName"], "User One");
        assert_eq!(
            response["privileges"],
            serde_json::json!(["revoke_wallet", "show_all_tasks"])
        );
    }

    fn storage_error() -> PersistenceError {
        PersistenceError::NoRowsUpdated
    }

    fn audit_log_error() -> Box<dyn std::error::Error + Send + Sync> {
        Box::new(PersistenceError::NoRowsUpdated)
    }

    fn revoke_wallet_payload() -> TaskPayload {
        TaskPayload::RevokeWallet(RevokeWalletParameters {
            wallet_ids: vec_nonempty!["wallet-1".to_string().into()].into(),
        })
    }

    #[test]
    fn session_cookie_is_secure_http_only_strict_and_session_only() {
        let cookie = session_cookie("the-session-id".to_string());

        assert_eq!(cookie.name(), SESSION_ID_COOKIE);
        assert_eq!(cookie.value(), "the-session-id");
        assert_eq!(cookie.http_only(), Some(true));
        assert_eq!(cookie.secure(), Some(true));
        assert_eq!(cookie.same_site(), Some(SameSite::Strict));
        assert_eq!(cookie.path(), Some("/"));
        assert_eq!(cookie.max_age(), None);
    }

    #[test]
    fn task_response_maps_display_names_not_user_ids() {
        let user = LoggedInUser {
            user_id: "user-1".to_string(),
            display_name: "User One".to_string(),
            privileges: HashSet::new(),
        };
        let task = AdminTask {
            id: Uuid::new_v4(),
            created_at: Utc::now(),
            created_by_user_id: "user-1".to_string(),
            created_by_display_name: "User One".to_string(),
            payload: revoke_wallet_payload(),
            task_reason: "reason".to_string(),
            status: TaskStatus::Created,
            withdrawal_comment: None,
            withdrawn_at: None,
            reviewed_at: None,
            reviewed_by_user_id: None,
            reviewed_by_display_name: None,
            review_comment: None,
            executed_at: None,
            execution_successful: None,
        };

        let response = TaskResponse::from((&user, task));

        assert_eq!(response.created_by, "User One");
    }

    #[rstest]
    #[case::invalid_request(
        TaskApiError::InvalidRequest(JsonRejection::MissingJsonContentType(MissingJsonContentType::default())),
        StatusCode::BAD_REQUEST
    )]
    #[case::create_missing_privilege(
        TaskApiError::Create(CreateTaskError::MissingPrivilege(MissingPrivileges::new(vec![Privilege::RevokeWallet]))),
        StatusCode::FORBIDDEN
    )]
    #[case::create_solution_disabled(
        TaskApiError::Create(CreateTaskError::RevokeSolutionDisabled),
        StatusCode::FORBIDDEN
    )]
    #[case::create_wallet_ids_not_found(
        TaskApiError::Create(CreateTaskError::WalletIdsNotFound(HashSet::from([WalletId::from(
            "wallet-1".to_string()
        )]))),
        StatusCode::BAD_REQUEST
    )]
    #[case::create_recovery_codes_already_unblocked(
        TaskApiError::Create(CreateTaskError::RecoveryCodesNotDenied(vec![RecoveryCode::from(
            "recovery-code-1".to_string()
        )])),
        StatusCode::NOT_FOUND
    )]
    #[case::create_storage(
        TaskApiError::Create(CreateTaskError::Storage(storage_error())),
        StatusCode::INTERNAL_SERVER_ERROR
    )]
    #[case::create_audit_log(
        TaskApiError::Create(CreateTaskError::AuditLog(audit_log_error())),
        StatusCode::INTERNAL_SERVER_ERROR
    )]
    #[case::withdraw_not_found(
        TaskApiError::Withdraw(WithdrawTaskError::NotFound(Uuid::new_v4())),
        StatusCode::NOT_FOUND
    )]
    #[case::withdraw_invalid_state(TaskApiError::Withdraw(WithdrawTaskError::InvalidState), StatusCode::CONFLICT)]
    #[case::withdraw_storage(
        TaskApiError::Withdraw(WithdrawTaskError::Storage(storage_error())),
        StatusCode::INTERNAL_SERVER_ERROR
    )]
    #[case::withdraw_audit_log(
        TaskApiError::Withdraw(WithdrawTaskError::AuditLog(audit_log_error())),
        StatusCode::INTERNAL_SERVER_ERROR
    )]
    #[case::review_not_found(
        TaskApiError::Review(ReviewTaskError::NotFound(Uuid::new_v4())),
        StatusCode::NOT_FOUND
    )]
    #[case::review_missing_privilege(
        TaskApiError::Review(ReviewTaskError::MissingPrivilege(MissingPrivileges::new(vec![Privilege::RevokeWallet]))),
        StatusCode::FORBIDDEN
    )]
    #[case::review_invalid_state(TaskApiError::Review(ReviewTaskError::InvalidState), StatusCode::CONFLICT)]
    #[case::review_storage(
        TaskApiError::Review(ReviewTaskError::Storage(storage_error())),
        StatusCode::INTERNAL_SERVER_ERROR
    )]
    #[case::review_audit_log(
        TaskApiError::Review(ReviewTaskError::AuditLog(audit_log_error())),
        StatusCode::INTERNAL_SERVER_ERROR
    )]
    #[case::list_storage(
        TaskApiError::List(ListTasksError::Storage(storage_error())),
        StatusCode::INTERNAL_SERVER_ERROR
    )]
    #[case::list_audit_log(
        TaskApiError::List(ListTasksError::AuditLog(audit_log_error())),
        StatusCode::INTERNAL_SERVER_ERROR
    )]
    #[case::execution_not_found(
        TaskApiError::Execution(ExecuteTaskError::NotFound(Uuid::new_v4())),
        StatusCode::NOT_FOUND
    )]
    #[case::execution_invalid_state(TaskApiError::Execution(ExecuteTaskError::InvalidState), StatusCode::CONFLICT)]
    #[case::execution_solution_disabled(
        TaskApiError::Execution(ExecuteTaskError::RevokeSolutionDisabled),
        StatusCode::FORBIDDEN
    )]
    #[case::execution_storage(
        TaskApiError::Execution(ExecuteTaskError::Storage(storage_error())),
        StatusCode::INTERNAL_SERVER_ERROR
    )]
    fn task_api_error_status_codes(#[case] error: TaskApiError, #[case] status: StatusCode) {
        assert_eq!(error.into_response().status(), status);
    }

    #[rstest]
    #[case::missing_privilege(
        WalletApiError::Check(GetWalletRevocationStateError::MissingPrivilege(MissingPrivileges::new(vec![Privilege::RevokeWallet]))),
        StatusCode::FORBIDDEN
    )]
    #[case::not_found(
        WalletApiError::Check(GetWalletRevocationStateError::NotFound(WalletId::from("wallet-1".to_string()))),
        StatusCode::NOT_FOUND
    )]
    #[case::storage(
        WalletApiError::Check(GetWalletRevocationStateError::Storage(storage_error())),
        StatusCode::INTERNAL_SERVER_ERROR
    )]
    fn wallet_api_error_status_codes(#[case] error: WalletApiError, #[case] status: StatusCode) {
        assert_eq!(error.into_response().status(), status);
    }

    #[rstest]
    #[case::missing_privilege(
        RecoveryCodeApiError::Summary(GetRecoveryCodeSummaryError::MissingPrivilege(MissingPrivileges::new(vec![Privilege::BlockUser]))),
        StatusCode::FORBIDDEN
    )]
    #[case::storage(
        RecoveryCodeApiError::Summary(GetRecoveryCodeSummaryError::Storage(storage_error())),
        StatusCode::INTERNAL_SERVER_ERROR
    )]
    fn recovery_code_api_error_status_codes(#[case] error: RecoveryCodeApiError, #[case] status: StatusCode) {
        assert_eq!(error.into_response().status(), status);
    }

    /// Sends a GET request to `/` through a router that applies [fetch_metadata], with the optional
    /// `Sec-Fetch-Site` header set to `sec_fetch_site`, and returns the response status.
    async fn fetch_metadata_status(sec_fetch_site: Option<&str>) -> StatusCode {
        let router = Router::new()
            .route("/", get(|| async { StatusCode::OK }))
            .layer(middleware::from_fn(fetch_metadata));

        let mut request = axum::http::Request::builder().uri("/");
        if let Some(value) = sec_fetch_site {
            request = request.header("sec-fetch-site", value);
        }
        let request = request.body(axum::body::Body::empty()).unwrap();

        tower::ServiceExt::oneshot(router, request).await.unwrap().status()
    }

    #[rstest]
    #[case::no_header_from_old_browser(None)]
    #[case::same_origin(Some("same-origin"))]
    #[case::user_initiated_navigation(Some("none"))]
    #[tokio::test]
    async fn fetch_metadata_allows_same_origin_and_user_initiated_requests(#[case] sec_fetch_site: Option<&str>) {
        assert_eq!(fetch_metadata_status(sec_fetch_site).await, StatusCode::OK);
    }

    #[rstest]
    #[case::same_site("same-site")]
    #[case::cross_site("cross-site")]
    #[case::unknown_value("some-future-value")]
    #[tokio::test]
    async fn fetch_metadata_rejects_same_site_and_cross_site_requests(#[case] sec_fetch_site: &str) {
        assert_eq!(fetch_metadata_status(Some(sec_fetch_site)).await, StatusCode::FORBIDDEN);
    }
}

#[cfg(all(test, feature = "db_test", feature = "hsm_test"))]
mod http_tests {
    use std::collections::HashSet;

    use axum::body::Body;
    use axum::body::to_bytes;
    use axum::http::HeaderValue;
    use axum::http::Request;
    use axum::http::header;
    use chrono::TimeDelta;
    use crypto::utils::random_string;
    use http::header::SET_COOKIE;
    use serde_json::Value;
    use serde_json::json;
    use tower::ServiceExt;
    use wallet_provider_domain::model::admin_portal_session::AdminPortalUserSession;
    use wallet_provider_domain::model::admin_portal_session::CsrfToken;
    use wallet_provider_domain::repository::AdminPortalRepository;
    use wallet_provider_service::admin_portal::Privilege;

    use super::*;
    use crate::test_support::TestState;
    use crate::test_support::post_json_request_with_csrf;
    use crate::test_support::setup_state;

    async fn setup_state_with_database_errors() -> TestState {
        let state = setup_state().await;
        state.repositories.as_ref().to_connection().close().await.unwrap();
        state
    }

    async fn setup_state_with_valid_user() -> (TestState, CookieJar, AdminPortalUserSession) {
        setup_state_with_user_roles(vec![
            "privilege_show_all_tasks".to_string(),
            "offline_access".to_string(),
        ])
        .await
    }

    /// Sets up the state with a stored session for a user with `roles`. Returns the state, a cookie jar holding the
    /// session cookie, and the stored session.
    async fn setup_state_with_user_roles(roles: Vec<String>) -> (TestState, CookieJar, AdminPortalUserSession) {
        let state = setup_state().await;
        let session_id = random_string(12);
        let session = AdminPortalUserSession {
            csrf_token: CsrfToken::generate(),
            user_id: "user_id".to_string(),
            display_name: "Jane Doe".to_string(),
            roles,
            id_token: "the-id-token".to_string(),
            expires_at: Utc::now() + TimeDelta::minutes(5),
        };
        state
            .repositories
            .insert_user_session(session_id.clone(), session.clone())
            .await
            .unwrap();
        let jar = CookieJar::new().add(Cookie::new(SESSION_ID_COOKIE, session_id));
        (state, jar, session)
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn login_reports_server_error_when_oidc_provider_is_unreachable() {
        let state = setup_state().await;

        let response = login(State(Arc::clone(&state)), Query(LoginQuery { login_hint: None })).await;

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn callback_without_state_redirects_to_frontend_error_page() {
        let state = setup_state().await;

        let response = callback(
            State(Arc::clone(&state)),
            CookieJar::new(),
            Query(CallbackQuery {
                state: None,
                code: None,
                error: None,
            }),
        )
        .await;

        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            response.headers().get(header::LOCATION).unwrap(),
            "https://portal.example.org/error?reason=invalid_state"
        );
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn callback_without_state_but_with_session_redirects_to_frontend_entry() {
        let (state, jar, _) = setup_state_with_valid_user().await;

        let response = callback(
            State(Arc::clone(&state)),
            jar,
            Query(CallbackQuery {
                state: Some("unknown-state".to_string()),
                code: None,
                error: None,
            }),
        )
        .await;

        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            response.headers().get(header::LOCATION).unwrap(),
            "https://portal.example.org/"
        );
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn logout_without_session_cookie_redirects_to_frontend_entry() {
        let state = setup_state().await;

        let response = logout(State(Arc::clone(&state)), CookieJar::new()).await;

        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            response.headers().get(header::LOCATION).unwrap(),
            "https://portal.example.org/"
        );
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn logout_redirects_to_error_page_for_database_errors() {
        let state = setup_state_with_database_errors().await;
        let cookie_jar = CookieJar::new().add(session_cookie("my_session".into()));

        // Build request parts with the cookie jar and get a cookie-jar with the session cookie set
        let mut parts = request_parts(&cookie_jar);
        let cookie_jar = CookieJar::from_request_parts(&mut parts, &state).await.unwrap();

        let response = logout(State(Arc::clone(&state)), cookie_jar).await;

        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        let location = Url::parse(response.headers().get(header::LOCATION).unwrap().to_str().unwrap()).unwrap();
        assert_eq!(location.path(), "/error");
        assert!(
            location
                .query_pairs()
                .any(|(key, value)| key == "reason" && !value.is_empty())
        );

        let set_cookie = response.headers().get(SET_COOKIE).unwrap().to_str().unwrap();
        assert!(
            set_cookie.starts_with("__Host-Http-sid=; HttpOnly; Secure; Path=/; Max-Age=0; Expires="),
            "Set-Cookie: {set_cookie}"
        );
    }

    fn request_parts(cookie_jar: &CookieJar) -> Parts {
        let mut request = Request::new(());
        for cookie in cookie_jar.iter() {
            request.headers_mut().append(
                header::COOKIE,
                format!("{}={}", cookie.name(), cookie.value()).parse().unwrap(),
            );
        }
        request.into_parts().0
    }

    async fn json_body<T: serde::de::DeserializeOwned>(response: Response) -> T {
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn authenticated_admin_user_without_session_cookie_is_rejected_with_401() {
        let state = setup_state().await;
        let mut parts = request_parts(&CookieJar::new());

        let response = AuthenticatedAdminUser::from_request_parts(&mut parts, &state)
            .await
            .expect_err("missing session cookie should be rejected");

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn authenticated_admin_user_with_unknown_session_cookie_is_rejected_with_401() {
        let state = setup_state().await;
        let jar = CookieJar::new().add(Cookie::new(SESSION_ID_COOKIE, "unknown-session"));
        let mut parts = request_parts(&jar);

        let response = AuthenticatedAdminUser::from_request_parts(&mut parts, &state)
            .await
            .expect_err("unknown session should be rejected");

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn authenticated_admin_user_reports_server_error_for_database_errors() {
        let state = setup_state_with_database_errors().await;
        let jar = CookieJar::new().add(Cookie::new(SESSION_ID_COOKIE, "my-session"));
        let mut parts = request_parts(&jar);

        let response = AuthenticatedAdminUser::from_request_parts(&mut parts, &state)
            .await
            .expect_err("database errors should reject extraction");

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    /// Returns the request parts for [jar], supplying [csrf_token] in the CSRF token header, if any.
    fn request_parts_with_csrf_token(jar: &CookieJar, csrf_token: Option<HeaderValue>) -> Parts {
        let mut parts = request_parts(jar);
        if let Some(csrf_token) = csrf_token {
            parts.headers.insert(CSRF_TOKEN_HEADER, csrf_token);
        }
        parts
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn csrf_protected_admin_user_accepts_the_session_csrf_token() {
        let (state, jar, session) = setup_state_with_valid_user().await;
        let csrf_token = HeaderValue::from_str(session.csrf_token.as_ref()).unwrap();
        let mut parts = request_parts_with_csrf_token(&jar, Some(csrf_token));

        let CsrfProtectedAdminUser(user) = CsrfProtectedAdminUser::from_request_parts(&mut parts, &state)
            .await
            .expect("the session's CSRF token should be accepted");

        assert_eq!(user.user_id, "user_id");
    }

    #[rstest::rstest]
    #[case::missing(None)]
    #[case::invalid(Some(HeaderValue::from_static("invalid")))]
    #[case::other_session(Some(HeaderValue::from_str(CsrfToken::generate().as_ref()).unwrap()))]
    #[case::not_visible_ascii(Some(HeaderValue::from_bytes(b"\xff").unwrap()))]
    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn csrf_protected_admin_user_rejects_other_csrf_tokens_with_403(#[case] csrf_token: Option<HeaderValue>) {
        let (state, jar, _) = setup_state_with_valid_user().await;
        let mut parts = request_parts_with_csrf_token(&jar, csrf_token);

        let response = CsrfProtectedAdminUser::from_request_parts(&mut parts, &state)
            .await
            .expect_err("a request without the session's CSRF token should be rejected");

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn csrf_protected_admin_user_without_session_is_rejected_with_401() {
        let state = setup_state().await;
        let csrf_token = HeaderValue::from_str(CsrfToken::generate().as_ref()).unwrap();
        let mut parts = request_parts_with_csrf_token(&CookieJar::new(), Some(csrf_token));

        let response = CsrfProtectedAdminUser::from_request_parts(&mut parts, &state)
            .await
            .expect_err("a request without a session should be rejected");

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn me_with_valid_session_reports_logged_in_user() {
        let (state, jar, _) = setup_state_with_valid_user().await;
        let mut parts = request_parts(&jar);
        let AuthenticatedAdminUser(user) = AuthenticatedAdminUser::from_request_parts(&mut parts, &state)
            .await
            .expect("valid session should be extracted");

        assert_eq!(user.user_id, "user_id");
        assert_eq!(user.display_name, "Jane Doe");
        assert_eq!(user.privileges, HashSet::from([Privilege::ShowAllTasks]));

        let response = me(AuthenticatedAdminUser(user)).await;

        assert_eq!(response.status(), StatusCode::OK);
        assert!(!response.headers().contains_key(header::SET_COOKIE));
        let json: Value = json_body(response).await;
        assert_eq!(
            json,
            serde_json::json!({"displayName": "Jane Doe", "privileges": ["show_all_tasks"]})
        );
    }

    #[rstest::rstest]
    #[case::create("POST", "/tasks")]
    #[case::list("GET", "/tasks?view=open")]
    #[case::withdraw("POST", "/tasks/00000000-0000-0000-0000-000000000000/withdraw")]
    #[case::review("POST", "/tasks/00000000-0000-0000-0000-000000000000/review")]
    #[case::check_wallet("POST", "/wallets/check")]
    #[case::check_recovery_code("POST", "/recovery-codes/check")]
    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn admin_portal_routes_require_authentication(#[case] method: &str, #[case] uri: &str) {
        let state = setup_state().await;
        let request = Request::builder().method(method).uri(uri).body(Body::empty()).unwrap();

        let response = router(Arc::clone(&state)).oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    async fn create_task_from_body(body: Value) -> Response {
        let state = setup_state().await;
        create_task(
            State(Arc::clone(&state)),
            CsrfProtectedAdminUser(LoggedInUser {
                user_id: "alice".to_owned(),
                display_name: "Alice".to_owned(),
                privileges: HashSet::from([Privilege::RevokeWallet]),
            }),
            Json::from_bytes(&serde_json::to_vec(&body).unwrap()),
        )
        .await
        .into_response()
    }

    #[rstest::rstest]
    #[case::missing_task_reason(json!({"taskType": "revoke_wallet", "taskParameters": {"walletIds": ["wallet-1"]}}))]
    #[case::not_an_object(json!("revoke_wallet"))]
    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn create_task_rejects_invalid_request_with_bad_request(#[case] body: Value) {
        let response = create_task_from_body(body).await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn create_task_rejects_unknown_wallet_ids_with_bad_request() {
        let response = create_task_from_body(json!({
            "taskType": "revoke_wallet",
            "taskParameters": {"walletIds": ["wallet-1"]},
            "taskReason": "because",
        }))
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    async fn check_wallet_with(wallet_id: &str, privileges: HashSet<Privilege>) -> Response {
        let state = setup_state().await;
        check_wallet(
            State(Arc::clone(&state)),
            CsrfProtectedAdminUser(LoggedInUser {
                user_id: "alice".to_owned(),
                display_name: "Alice".to_owned(),
                privileges,
            }),
            Ok(Json(CheckWalletRequest {
                wallet_id: WalletId::from(wallet_id.to_string()),
            })),
        )
        .await
        .into_response()
    }

    fn session_cookie_header(jar: &CookieJar) -> String {
        let cookie = jar.get(SESSION_ID_COOKIE).unwrap();
        format!("{}={}", cookie.name(), cookie.value())
    }

    #[rstest::rstest]
    #[case::invalid_body(json!({}), StatusCode::BAD_REQUEST)]
    #[case::unknown_code_returns_ok(
        json!({"recoveryCode": "54aa94af2afc4da286967253a33a61410f0d069c0d77ff748fd83e9fc82c7526"}),
        StatusCode::OK
    )]
    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn check_recovery_code_response_status(#[case] body: Value, #[case] status: StatusCode) {
        let (state, jar, session) = setup_state_with_user_roles(vec!["privilege_block_user".to_string()]).await;

        let request = post_json_request_with_csrf(
            "/recovery-codes/check",
            &session_cookie_header(&jar),
            session.csrf_token.as_ref(),
            &body,
        );
        let response = router(Arc::clone(&state)).oneshot(request).await.unwrap();

        assert_eq!(response.status(), status);
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn check_wallet_rejects_missing_privilege_with_forbidden() {
        let response = check_wallet_with("wallet-1", HashSet::new()).await;

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn check_wallet_reports_unknown_wallet_with_not_found() {
        let response = check_wallet_with("wallet-1", HashSet::from([Privilege::RevokeWallet])).await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    /// Asserts the headers that the admin portal router adds to every response.
    fn assert_security_headers(response: &Response) {
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    }

    fn with_sec_fetch_site(mut request: Request<Body>, sec_fetch_site: &'static str) -> Request<Body> {
        request
            .headers_mut()
            .insert("sec-fetch-site", HeaderValue::from_static(sec_fetch_site));
        request
    }

    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn cross_site_oidc_callback_is_not_blocked_by_fetch_metadata() {
        let state = setup_state().await;
        let request = Request::builder().uri("/auth/callback").body(Body::empty()).unwrap();

        let response = router(Arc::clone(&state))
            .oneshot(with_sec_fetch_site(request, "cross-site"))
            .await
            .unwrap();

        // Reaching the handler shows the request got past Fetch Metadata; it then rejects the missing `state`.
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            response.headers().get(header::LOCATION).unwrap(),
            "https://portal.example.org/error?reason=invalid_state"
        );
        assert_security_headers(&response);
    }

    /// Every route except the OIDC callback must reject cross-site requests. No session is supplied, so without
    /// Fetch Metadata each handler would answer with 401 (or a redirect for login/logout): a 403 can only come from
    /// the Fetch Metadata layer.
    #[rstest::rstest]
    #[case::login("GET", "/auth/login")]
    #[case::csrf_token("GET", "/api/csrf-token")]
    #[serial_test::serial(hsm)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn cross_site_requests_are_forbidden(#[case] method: &str, #[case] uri: &str) {
        let state = setup_state().await;
        let request = Request::builder().method(method).uri(uri).body(Body::empty()).unwrap();

        let response = router(Arc::clone(&state))
            .oneshot(with_sec_fetch_site(request, "cross-site"))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_security_headers(&response);
    }
}
