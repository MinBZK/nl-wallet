use std::marker::PhantomData;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use axum::Form;
use axum::Json;
use axum::Router;
use axum::extract::FromRequestParts;
use axum::extract::Path;
use axum::extract::Query;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::HeaderName;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::Redirect;
use axum::response::Response;
use axum::routing::get;
use axum::routing::post;
use axum_extra::TypedHeader;
use axum_extra::headers;
use axum_extra::headers::Authorization;
use axum_extra::headers::CacheControl;
use axum_extra::headers::Header;
use axum_extra::headers::authorization::Credentials;
use crypto::keys::EcdsaKeySend;
use http::header::ACCEPT;
use http::header::ACCEPT_LANGUAGE;
use http::header::CONTENT_TYPE;
use http::header::VARY;
use http::header::WWW_AUTHENTICATE;
use http::request::Parts;
use http_utils::mediatype::MediaType;
use http_utils::mediatype::find_content_type_from_accept;
use http_utils::reqwest::APPLICATION_JWT;
use language_tags::LanguageTag;
use oauth::authorization::PushedAuthorizationRequest;
use oauth::authorization::PushedAuthorizationResponse;
use oauth::dpop::DPOP_HEADER_NAME;
use oauth::dpop::DPOP_NONCE_HEADER_NAME;
use oauth::dpop::Dpop;
use oauth::dpop::DpopNonce;
use oauth::errors::AuthorizationErrorCode;
use oauth::errors::BodyOrRedirectErrorResponse;
use oauth::errors::ErrorResponse;
use oauth::token::AccessToken;
use oauth::token::AuthorizationCode;
use openid4vc::authorization::VciAuthorizationRequest;
use openid4vc::authorization_code_flow::AuthorizationCodeFlow;
use openid4vc::authorizing_issuer::AuthorizingIssuer;
use openid4vc::client_auth::AttestationChallenge;
use openid4vc::credential_offer::CredentialOffer;
use openid4vc::errors::CredentialErrorCode;
use openid4vc::errors::ParErrorCode;
use openid4vc::errors::VciTokenErrorCode;
use openid4vc::issuer::CREDENTIAL_ENDPOINT_PATH;
use openid4vc::issuer::CREDENTIAL_OFFER_ENDPOINT_PATH;
use openid4vc::issuer::CredentialRequestError;
use openid4vc::issuer::IssuanceData;
use openid4vc::issuer::IssuanceError;
use openid4vc::issuer::Issuer;
use openid4vc::metadata::issuer_metadata::CredentialConfigurationId;
use openid4vc::metadata::oauth_metadata::IssuerAuthorizationServerMetadata;
use openid4vc::nonce::response::NonceResponse;
use openid4vc::nonce::store::NonceStore;
use openid4vc::pre_authorizing_issuer::PreAuthorizingIssuer;
use openid4vc::server_state::SessionStore;
use openid4vc::store::Store;
use openid4vc::token::VciTokenRequest;
use openid4vc::token::VciTokenResponse;
use sd_jwt_vc_metadata::TypeMetadataDocuments;
use token_status_list::status_list_service::StatusListService;
use tracing::warn;
use utils::generator::TimeGenerator;
use wscd::payload::wia::WIA_HEADER_NAME;
use wscd::payload::wia::WIA_POP_HEADER_NAME;
use wscd::payload::wia::Wia;
use wscd::payload::wia::WiaDisclosure;
use wscd::payload::wia::WiaPop;

const APPLICATION_JWT_MEDIA_TYPE: MediaType =
    MediaType::new(mediatype::names::APPLICATION, mediatype::names::JWT, None);

const ISSUER_METADATA_TTL: Duration = Duration::from_secs(3600);

/// Axum state for the Issuance Phase router (and the pre-authorized-code `/token` route).
struct IssuanceState<K, L, S, N> {
    issuer: Arc<Issuer<K, L, S, N>>,
}

// Implement `Clone` manually, because `#[derive(Clone)]` unnecessarily adds `Clone` bounds on its type parameters,
// which we don't want.
impl<K, L, S, N> Clone for IssuanceState<K, L, S, N> {
    fn clone(&self) -> Self {
        Self {
            issuer: self.issuer.clone(),
        }
    }
}

/// Axum state for the Pre-Authorized Issuance router.
struct PreAuthorizingState<K, L, S, N> {
    pre_authorizing_issuer: Arc<PreAuthorizingIssuer<K, L, S, N>>,
}

// Implement `Clone` manually, because `#[derive(Clone)]` unnecessarily adds `Clone` bounds on its type parameters,
// which we don't want.
impl<K, L, S, N> Clone for PreAuthorizingState<K, L, S, N> {
    fn clone(&self) -> Self {
        Self {
            pre_authorizing_issuer: self.pre_authorizing_issuer.clone(),
        }
    }
}

/// Axum state for the Authorization Phase router.
struct AuthorizationState<K, L, S, N, PAS, AF> {
    authorizing_issuer: Arc<AuthorizingIssuer<K, L, S, N, PAS, AF>>,
}

// Implement `Clone` manually, because `#[derive(Clone)]` unnecessarily adds `Clone` bounds on its type parameters,
// which we don't want.
impl<K, L, S, N, PAS, AF> Clone for AuthorizationState<K, L, S, N, PAS, AF> {
    fn clone(&self) -> Self {
        Self {
            authorizing_issuer: self.authorizing_issuer.clone(),
        }
    }
}

/// Creates a router with a single endpoint for the [`PreAuthorizingIssuer`], which serves Credential Offers based on
/// their Pre-Authorized Code.
pub fn create_pre_authorizing_router<K, L, S, N>(
    pre_authorizing_issuer: Arc<PreAuthorizingIssuer<K, L, S, N>>,
) -> Router
where
    K: Send + Sync + 'static,
    L: Send + Sync + 'static,
    S: SessionStore<IssuanceData> + Send + Sync + 'static,
    N: Send + Sync + 'static,
{
    let credential_offer_path = format!("/issuance/{CREDENTIAL_OFFER_ENDPOINT_PATH}/{{code}}");

    Router::new()
        .route(&credential_offer_path, get(pre_authorized_credential_offer))
        .with_state(PreAuthorizingState { pre_authorizing_issuer })
}

/// Authorization Phase endpoints (PAR + `/authorize`). The wallet's `/token` request is
/// served by [`create_issuance_router`] in both flows; the auth-code-flow callback is owned
/// by the concrete [`AuthorizationCodeFlow`] impl and mounted by the binary.
pub fn create_authorization_router<K, L, S, N, PAS, AF>(
    authorizing_issuer: Arc<AuthorizingIssuer<K, L, S, N, PAS, AF>>,
) -> Router
where
    K: Send + Sync + 'static,
    L: Send + Sync + 'static,
    S: SessionStore<IssuanceData> + Send + Sync + 'static,
    N: NonceStore + Send + Sync + 'static,
    PAS: Store<String, VciAuthorizationRequest> + Send + Sync + 'static,
    AF: AuthorizationCodeFlow + Send + Sync + 'static,
{
    let credential_offer_path = format!("/issuance/{CREDENTIAL_OFFER_ENDPOINT_PATH}");

    Router::new()
        .route(&credential_offer_path, get(authorization_code_credential_offer))
        .route("/issuance/par", post(pushed_authorization_request))
        .route("/issuance/authorize", get(authorize))
        .with_state(AuthorizationState { authorizing_issuer })
}

/// Issuance Phase endpoints (token / credential / nonce / metadata). Handles `/issuance/token`
/// for both pre-authorized and authization-code sessions — the inner
/// [`Issuer::process_token_request`] dispatches on the variant. Auth-code deployments mount
/// this alongside [`create_authorization_router`]; pre-auth deployments mount it standalone.
pub fn create_issuance_router<K, L, S, N>(issuer: Arc<Issuer<K, L, S, N>>) -> Router
where
    K: EcdsaKeySend + Sync + 'static,
    L: StatusListService + Send + Sync + 'static,
    S: SessionStore<IssuanceData> + Send + Sync + 'static,
    N: NonceStore + Send + Sync + 'static,
{
    let credential_path = format!("/issuance/{CREDENTIAL_ENDPOINT_PATH}");

    let router = Router::new()
        .route("/.well-known/openid-credential-issuer", get(credential_metadata))
        .route("/.well-known/oauth-authorization-server", get(oauth_metadata))
        .route("/issuance/client_auth_challenge", post(client_auth_challenge))
        .route("/issuance/token", post(token))
        .route("/issuance/type_metadata/{id}", get(type_metadata))
        .route("/issuance/nonce", post(nonce))
        .route(&credential_path, post(credential));

    router.with_state(IssuanceState { issuer })
}

async fn pre_authorized_credential_offer<K, L, S, N>(
    State(state): State<PreAuthorizingState<K, L, S, N>>,
    Path(code): Path<AuthorizationCode>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, StatusCode>
where
    S: SessionStore<IssuanceData>,
{
    // Note that this intentionally does not parse the `Accept-Language` header as specified by RFC 3282, but instead
    // tries to parse the entire header contents as a single language tag and forwards this to the
    // `PreAuthorizingIssuer`. As this Issuer implementation is only meant to work with our Wallet and we know that this
    // Wallet implementation will only ever send a single language, this extremely naive implementation suffices.
    let accept_language = headers
        .get(ACCEPT_LANGUAGE)
        .and_then(|header| header.to_str().ok())
        .and_then(|header| LanguageTag::parse(header).ok());

    let credential_offer = state
        .pre_authorizing_issuer
        .credential_offer(code, accept_language.as_ref())
        .await
        .map_err(|error| match error {
            IssuanceError::UnexpectedState | IssuanceError::UnknownSession(_) => StatusCode::NOT_FOUND,
            IssuanceError::SessionStore(_) | IssuanceError::DpopInvalid(_) => StatusCode::INTERNAL_SERVER_ERROR,
        })
        .inspect_err(|error| warn!("pre-authorized credential offer request failed: {error}"))?;

    Ok(([(VARY, ACCEPT_LANGUAGE)], Json(credential_offer)))
}

async fn authorization_code_credential_offer<K, L, S, N, PAS, AF>(
    State(state): State<AuthorizationState<K, L, S, N, PAS, AF>>,
) -> Json<CredentialOffer> {
    Json(state.authorizing_issuer.authorization_code_credential_offer())
}

async fn pushed_authorization_request<K, L, S, N, PAS, AF>(
    State(state): State<AuthorizationState<K, L, S, N, PAS, AF>>,
    wia_headers: WiaHeaders<ParErrorCode>,
    Form(authorization_request): Form<VciAuthorizationRequest>,
) -> Result<(StatusCode, Json<PushedAuthorizationResponse>), ErrorResponse<ParErrorCode>>
where
    PAS: Store<String, VciAuthorizationRequest>,
    N: NonceStore,
{
    let response = state
        .authorizing_issuer
        .process_pushed_authorization_request(authorization_request, &wia_headers.into())
        .await
        .inspect_err(|error| warn!("processing pushed authorization request failed: {error}"))?;

    Ok((StatusCode::CREATED, Json(response)))
}

async fn authorize<K, L, S, N, PAS, AF>(
    State(state): State<AuthorizationState<K, L, S, N, PAS, AF>>,
    Query(PushedAuthorizationRequest { request_uri, client_id }): Query<PushedAuthorizationRequest>,
) -> Result<Redirect, BodyOrRedirectErrorResponse<AuthorizationErrorCode>>
where
    S: SessionStore<IssuanceData>,
    PAS: Store<String, VciAuthorizationRequest>,
    AF: AuthorizationCodeFlow,
{
    let redirect_url = state
        .authorizing_issuer
        .process_authorize(&request_uri, &client_id)
        .await
        .inspect_err(|error| warn!("processing authorization request failed: {error}"))?;

    Ok(Redirect::to(redirect_url.as_str()))
}

async fn credential_metadata<K, L, S, N>(
    headers: HeaderMap,
    State(state): State<IssuanceState<K, L, S, N>>,
) -> Result<Response, StatusCode>
where
    K: EcdsaKeySend,
{
    // Check for signed request
    match find_content_type_from_accept(
        headers.get(ACCEPT),
        |mt| (mt == APPLICATION_JWT_MEDIA_TYPE).then_some(()),
        (),
    ) {
        Ok(Some(_)) => state
            .issuer
            .signed_metadata(ISSUER_METADATA_TTL, &TimeGenerator)
            .await
            .map(IntoResponse::into_response)
            .map_err(|err| {
                warn!("Could not sign issuer metadata: {err:?}");
                StatusCode::INTERNAL_SERVER_ERROR
            }),
        Ok(None) => Err(StatusCode::NOT_ACCEPTABLE),
        Err(err) => {
            tracing::info!("Invalid accept header: {err}");
            Err(StatusCode::BAD_REQUEST)
        }
    }
}

async fn oauth_metadata<K, L, S, N>(
    State(state): State<IssuanceState<K, L, S, N>>,
) -> Json<IssuerAuthorizationServerMetadata> {
    Json(state.issuer.oauth_metadata())
}

async fn client_auth_challenge<K, L, S, N>(
    State(state): State<IssuanceState<K, L, S, N>>,
) -> Result<(TypedHeader<CacheControl>, Json<AttestationChallenge>), StatusCode>
where
    N: NonceStore,
{
    let attestation_challenge = state.issuer.generate_nonce().await.map_err(|error| {
        warn!("generating fresh attestation_challenge failed: {}", error);

        // Any error that occurs while generating the nonce is de facto a problem with the server.
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    // Including this header is mandatory.
    // See: <https://datatracker.ietf.org/doc/html/draft-ietf-oauth-attestation-based-client-auth-07#section-8-8>
    let header = TypedHeader(CacheControl::new().with_no_store());
    let body = Json(AttestationChallenge { attestation_challenge });

    Ok((header, body))
}

async fn token<K, L, S, N>(
    State(state): State<IssuanceState<K, L, S, N>>,
    wia_headers: WiaHeaders<VciTokenErrorCode>,
    TypedHeader(DpopHeader(dpop)): TypedHeader<DpopHeader>,
    Form(token_request): Form<VciTokenRequest>,
) -> Result<Json<VciTokenResponse>, ErrorResponse<VciTokenErrorCode>>
where
    K: EcdsaKeySend,
    S: SessionStore<IssuanceData>,
    N: NonceStore,
{
    let response = state
        .issuer
        .process_token_request(token_request, dpop, wia_headers.into())
        .await
        .inspect_err(|error| warn!("processing token request failed: {error}"))?;

    Ok(Json(response))
}

async fn type_metadata<K, L, S, N>(
    State(state): State<IssuanceState<K, L, S, N>>,
    Path(id): Path<CredentialConfigurationId>,
) -> Result<Json<TypeMetadataDocuments>, StatusCode> {
    state
        .issuer
        .type_metadata(&id)
        .map(|metadata| Ok(Json(metadata)))
        .unwrap_or_else(|| Err(StatusCode::NOT_FOUND))
}

async fn nonce<K, L, S, N>(State(state): State<IssuanceState<K, L, S, N>>) -> Result<impl IntoResponse, StatusCode>
where
    N: NonceStore,
{
    let c_nonce = state.issuer.generate_nonce().await.map_err(|error| {
        warn!("generating fresh c_nonce failed: {}", error);

        // Any error that occurs while generating the nonce is de facto a problem with the server.
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    let dpop_nonce = state.issuer.generate_dpop_nonce().await.map_err(|error| {
        warn!("generating fresh DPoP nonce failed: {}", error);
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    // Including this header is mandated by the OpenID4VCI specification.
    // See: <https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-7.2-3>
    let header = TypedHeader(CacheControl::new().with_no_store());
    let body = Json(NonceResponse { c_nonce });

    Ok((header, [(DPOP_NONCE_HEADER_NAME, dpop_nonce.to_string())], body))
}

async fn credential<K, L, S, N>(
    State(state): State<IssuanceState<K, L, S, N>>,
    TypedHeader(Authorization(authorization_header)): TypedHeader<Authorization<DpopBearer>>,
    TypedHeader(DpopHeader(dpop)): TypedHeader<DpopHeader>,
    credential_request_jwe: String,
) -> Result<Response, CredentialErrorResponse>
where
    K: EcdsaKeySend,
    L: StatusListService,
    S: SessionStore<IssuanceData>,
    N: NonceStore,
{
    let access_token = authorization_header.into();
    let response = state
        .issuer
        .process_credential_request(&access_token, dpop, &credential_request_jwe, &TimeGenerator)
        .await;
    let jwe = match response {
        Err(CredentialRequestError::MissingDpopNonce) => {
            // Only challenge after the access token and DPoP signature/key binding have been verified.
            let nonce = state.issuer.generate_dpop_nonce().await.map_err(|error| {
                warn!("could not generate a DPoP nonce for the credential challenge");
                CredentialRequestError::DpopNonceStore(Box::new(error))
            })?;
            return Err(CredentialErrorResponse {
                error: CredentialRequestError::MissingDpopNonce.into(),
                dpop_nonce: Some(nonce),
            });
        }
        result => result.inspect_err(|error| warn!("processing credential request failed: {error}"))?,
    };

    // The `Issuer` will always encrypt the Credential Response, so set the correct `Content-Type` for JWE.
    let response = ([(CONTENT_TYPE, APPLICATION_JWT)], jwe).into_response();

    // According to <https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-8.3-2.2>, the
    // issuer should respond with a 202 status code in case of a deferred `CredentialResponse`. As we do not support
    // deferred responses, the status code is always 200.

    Ok(response)
}

struct CredentialErrorResponse {
    error: ErrorResponse<CredentialErrorCode>,
    dpop_nonce: Option<DpopNonce>,
}

impl From<CredentialRequestError> for CredentialErrorResponse {
    fn from(error: CredentialRequestError) -> Self {
        Self {
            error: error.into(),
            dpop_nonce: None,
        }
    }
}

impl IntoResponse for CredentialErrorResponse {
    fn into_response(self) -> Response {
        let authenticate = match self.error.error {
            CredentialErrorCode::InvalidDpopProof => Some("DPoP error=\"invalid_dpop_proof\", algs=\"ES256\""),
            CredentialErrorCode::UseDpopNonce => Some("DPoP error=\"use_dpop_nonce\", algs=\"ES256\""),
            _ => None,
        };
        let mut response = self.error.into_response();
        if let Some(authenticate) = authenticate {
            response
                .headers_mut()
                .insert(WWW_AUTHENTICATE, HeaderValue::from_static(authenticate));
        }
        if let Some(nonce) = self.dpop_nonce {
            return (
                TypedHeader(CacheControl::new().with_no_store()),
                [(DPOP_NONCE_HEADER_NAME, nonce.to_string())],
                response,
            )
                .into_response();
        }
        response
    }
}

#[derive(Debug, Clone)]
struct WiaHeaders<E>(Wia, WiaPop, PhantomData<E>);

impl<E> From<WiaHeaders<E>> for WiaDisclosure {
    fn from(WiaHeaders(wia, wia_pop, _): WiaHeaders<E>) -> Self {
        WiaDisclosure::new(wia, wia_pop)
    }
}

trait WiaRejection: Sized + Send + Sync + 'static {
    fn invalid_client_attestation(description: String) -> ErrorResponse<Self>;
}

impl WiaRejection for ParErrorCode {
    fn invalid_client_attestation(description: String) -> ErrorResponse<Self> {
        ErrorResponse {
            error: Self::InvalidClientAttestation,
            error_description: Some(description),
            error_uri: None,
        }
    }
}

impl WiaRejection for VciTokenErrorCode {
    fn invalid_client_attestation(description: String) -> ErrorResponse<Self> {
        ErrorResponse {
            error: Self::InvalidClientAttestation,
            error_description: Some(description),
            error_uri: None,
        }
    }
}

impl<S, E> FromRequestParts<S> for WiaHeaders<E>
where
    S: Send + Sync,
    E: WiaRejection,
    ErrorResponse<E>: IntoResponse,
{
    type Rejection = ErrorResponse<E>;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let wia = parse_from_header::<Wia, E>(WIA_HEADER_NAME, parts)?;
        let wia_pop = parse_from_header::<WiaPop, E>(WIA_POP_HEADER_NAME, parts)?;
        Ok(Self(wia, wia_pop, PhantomData))
    }
}

fn parse_from_header<T: FromStr, E: WiaRejection>(name: &str, parts: &mut Parts) -> Result<T, ErrorResponse<E>> {
    let mut headers = parts.headers.get_all(name.to_lowercase()).into_iter();

    let header = headers
        .next()
        .ok_or_else(|| E::invalid_client_attestation(format!("missing header '{name}'")))?;

    if headers.next().is_some() {
        return Err(E::invalid_client_attestation(format!("duplicate header '{name}'")));
    }

    header
        .to_str()
        .map_err(|_| E::invalid_client_attestation(format!("header '{name}' contains non-UTF-8 bytes")))?
        .parse()
        .map_err(|_| E::invalid_client_attestation(format!("header '{name}' is not a valid JWT")))
}

static DPOP_HEADER_NAME_LOWERCASE: HeaderName = HeaderName::from_static("dpop");

pub struct DpopHeader(Dpop);

impl Header for DpopHeader {
    fn name() -> &'static HeaderName {
        &DPOP_HEADER_NAME_LOWERCASE
    }

    fn decode<'i, I>(values: &mut I) -> Result<Self, headers::Error>
    where
        Self: Sized,
        I: Iterator<Item = &'i HeaderValue>,
    {
        // Exactly one value must be provided
        let value = values.next().ok_or(headers::Error::invalid())?;
        if values.next().is_some() {
            return Err(headers::Error::invalid());
        }

        let value = value
            .to_str()
            .map_err(|_| headers::Error::invalid())?
            .parse()
            .map_err(|_| headers::Error::invalid())?;
        Ok(DpopHeader(value))
    }

    fn encode<E: Extend<HeaderValue>>(&self, values: &mut E) {
        let DpopHeader(dpop) = self;
        values.extend(HeaderValue::from_bytes(dpop.as_ref().serialization().as_bytes()));
    }
}

#[derive(Clone, Debug)]
pub struct DpopBearer(String);

impl From<DpopBearer> for AccessToken {
    fn from(value: DpopBearer) -> Self {
        value.0.into()
    }
}

impl Credentials for DpopBearer {
    const SCHEME: &'static str = DPOP_HEADER_NAME;

    fn decode(value: &HeaderValue) -> Option<Self> {
        value
            .to_str()
            .ok() // + 1 to account for space after "DPoP"
            .map(|value| Self(value[(DPOP_HEADER_NAME.len() + 1)..].to_string()))
    }

    fn encode(&self) -> HeaderValue {
        HeaderValue::from_str(&(DPOP_HEADER_NAME.to_string() + " " + &self.0)).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::FromRequestParts;
    use axum::http::HeaderValue;
    use axum::http::Request;
    use axum::http::request::Parts;
    use openid4vc::errors::VciTokenErrorCode;
    use rstest::rstest;
    use wscd::payload::wia::WIA_HEADER_NAME;
    use wscd::payload::wia::WIA_POP_HEADER_NAME;

    use super::WiaHeaders;

    const VALID_WIA: &str = "header.payload.signature";
    const VALID_WIA_POP: &str = "header2.payload2.signature2";

    fn request_parts(headers: &[(&str, &[u8])]) -> Parts {
        let mut builder = Request::builder().uri("/");
        for (name, value) in headers {
            builder = builder.header(*name, HeaderValue::from_bytes(value).unwrap());
        }
        builder.body(Body::empty()).unwrap().into_parts().0
    }

    #[tokio::test]
    async fn should_accept_valid_headers() {
        let mut parts = request_parts(&[
            (WIA_HEADER_NAME, VALID_WIA.as_bytes()),
            (WIA_POP_HEADER_NAME, VALID_WIA_POP.as_bytes()),
        ]);

        let WiaHeaders(wia, wia_pop, _) = WiaHeaders::<VciTokenErrorCode>::from_request_parts(&mut parts, &())
            .await
            .unwrap();

        assert_eq!(wia.serialization(), VALID_WIA);
        assert_eq!(wia_pop.serialization(), VALID_WIA_POP);
    }

    #[rstest]
    #[case::missing_wia(&[(WIA_POP_HEADER_NAME, VALID_WIA_POP.as_bytes())], "missing header 'oauth-client-attestation'")]
    #[case::missing_wia_pop(&[(WIA_HEADER_NAME, VALID_WIA.as_bytes())], "missing header 'oauth-client-attestation-pop'")]
    #[case::duplicate_wia(
        &[
            (WIA_HEADER_NAME, VALID_WIA.as_bytes()),
            (WIA_HEADER_NAME, VALID_WIA.as_bytes()),
            (WIA_POP_HEADER_NAME, VALID_WIA_POP.as_bytes()),
        ],
        "duplicate header 'oauth-client-attestation'"
    )]
    #[case::duplicate_wia_pop(
        &[
            (WIA_HEADER_NAME, VALID_WIA.as_bytes()),
            (WIA_POP_HEADER_NAME, VALID_WIA_POP.as_bytes()),
            (WIA_POP_HEADER_NAME, VALID_WIA_POP.as_bytes()),
        ],
        "duplicate header 'oauth-client-attestation-pop'"
    )]
    #[case::non_utf8_wia(&[(WIA_HEADER_NAME, &[0xff, 0xfe][..]), (WIA_POP_HEADER_NAME, VALID_WIA_POP.as_bytes())], "non-UTF-8 bytes")]
    #[case::invalid_jwt_wia(&[(WIA_HEADER_NAME, &b"not-a-jwt"[..]), (WIA_POP_HEADER_NAME, VALID_WIA_POP.as_bytes())], "not a valid JWT")]
    #[tokio::test]
    async fn should_reject_invalid_headers(#[case] headers: &[(&str, &[u8])], #[case] expected_description: &str) {
        let mut parts = request_parts(headers);

        let error = WiaHeaders::<VciTokenErrorCode>::from_request_parts(&mut parts, &())
            .await
            .unwrap_err();

        assert_eq!(error.error, VciTokenErrorCode::InvalidClientAttestation);
        assert!(
            error
                .error_description
                .as_deref()
                .unwrap()
                .contains(expected_description),
            "unexpected error description: {:?}",
            error.error_description
        );
    }
}
