use std::assert_matches;
use std::collections::HashMap;
use std::net::IpAddr;
use std::net::SocketAddr;
use std::process;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::LazyLock;
use std::time::Duration;

use attestation_data::credential_payload::CredentialContents;
use attestation_data::credential_payload::CredentialPayload;
use attestation_data::disclosure::AttestationRequest;
use attestation_data::disclosure::DisclosedAttestations;
use attestation_data::disclosure::DisclosedAttributes;
use attestation_data::disclosure::RequestedClaimPaths;
use attestation_data::registration_certificate::RegistrationCertificateEnvelope;
use attestation_data::registration_certificate::mock::MockRegistrationCertificate;
use attestation_data::registration_certificate::mock::StaticStatusListClient;
use attestation_types::claim_path::ClaimPath;
use attestation_types::credential_format::Format;
use attestation_types::pid_constants::PID_MDOC_DOCTYPE;
use attestation_types::pid_constants::pid_attestation_type;
use attestation_types::status_claim::StatusListClaim;
use chrono::DateTime;
use chrono::Utc;
use crypto::examples::EXAMPLE_KEY_IDENTIFIER;
use crypto::keys::PublicKeyRef;
use crypto::mock_remote::DisclosureMockRemoteWscd;
use crypto::server_keys::KeyPair;
use crypto::server_keys::generate::Ca;
use crypto::trust_anchor::TrustAnchors;
use crypto::x509::crl::mock::MockCertificateCrlVerifier;
use dcql::CredentialQuery;
use dcql::Query;
use dcql::normalized::NormalizedCredentialRequest;
use dcql::unique_id_vec::UniqueIdVec;
use futures::FutureExt;
use http::StatusCode;
use http_utils::error::HttpJsonErrorBody;
use http_utils::reqwest::HttpClient;
use http_utils::reqwest::default_reqwest_client_builder;
use http_utils::urls::BaseUrl;
use itertools::Itertools;
use mdoc::holder::Mdoc;
use mdoc::holder::disclosure::PartialMdoc;
use openid4vc::disclosure_session::DisclosableAttestations;
use openid4vc::disclosure_session::DisclosureClient;
use openid4vc::disclosure_session::DisclosureSession;
use openid4vc::disclosure_session::DisclosureTrustAnchors;
use openid4vc::disclosure_session::DisclosureUriSource;
use openid4vc::disclosure_session::HttpVpMessageClient;
use openid4vc::disclosure_session::VpDisclosureClient;
use openid4vc::server_state::MemorySessionStore;
use openid4vc::server_state::SessionStore;
use openid4vc::server_state::SessionStoreTimeouts;
use openid4vc::server_state::SessionToken;
use openid4vc::verifier::DisclosureData;
use openid4vc::verifier::SessionType;
use openid4vc::verifier::SessionTypeReturnUrl;
use openid4vc::verifier::StatusResponse;
use openid4vc_server::verifier::StartDisclosureRequest;
use openid4vc_server::verifier::StartDisclosureResponse;
use openid4vc_server::verifier::StatusParams;
use parking_lot::RwLock;
use reqwest::Client;
use reqwest::Response;
use rstest::rstest;
use sd_jwt::builder::SignedSdJwt;
use sd_jwt_vc_metadata::NormalizedTypeMetadata;
use server_utils::settings::Authentication;
use server_utils::settings::Server;
use server_utils::settings::ServerAuth;
use server_utils::settings::Settings;
use server_utils::settings::Storage;
use server_utils::status_list_token_cache_settings::StatusListTokenCacheSettings;
use ssri::Integrity;
use token_status_list::verification::client::StatusListClient;
use token_status_list::verification::client::mock::StatusListClientStub;
use tokio::net::TcpListener;
use tokio::time;
use url::Url;
use utils::generator::mock::MockTimeGenerator;
use utils::vec_nonempty;
use verification_server::server;
use verification_server::settings::UseCaseSettings;
use verification_server::settings::VerifierSettings;

const USECASE_NAME: &str = "usecase";

static EXAMPLE_START_DISCLOSURE_REQUEST: LazyLock<StartDisclosureRequest> = LazyLock::new(|| StartDisclosureRequest {
    usecase: USECASE_NAME.to_string(),
    dcql_query: Some(Query::new_mock_mdoc_iso_example()),
    return_url_template: Some("https://return.url/{session_token}".parse().unwrap()),
});

fn memory_storage_settings() -> Storage {
    // Set up the default storage timeouts.
    let default_store_timeouts = SessionStoreTimeouts::default();

    Storage {
        url: "memory://".parse().unwrap(),
        expiration_minutes: (default_store_timeouts.expiration.as_secs() / 60).try_into().unwrap(),
        successful_deletion_minutes: (default_store_timeouts.successful_deletion.as_secs() / 60)
            .try_into()
            .unwrap(),
        failed_deletion_minutes: (default_store_timeouts.failed_deletion.as_secs() / 60)
            .try_into()
            .unwrap(),
    }
}

async fn internal_server_settings_and_listener() -> (ServerAuth, Option<TcpListener>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    (
        ServerAuth::InternalEndpoint(Server {
            ip: addr.ip(),
            port: addr.port(),
        }),
        Some(listener),
    )
}

async fn wallet_server_settings_and_listener(
    internal_server: ServerAuth,
    request: &StartDisclosureRequest,
) -> (
    VerifierSettings,
    TcpListener,
    Ca,
    TrustAnchors,
    MockCertificateCrlVerifier,
    TrustAnchors,
    StaticStatusListClient,
) {
    // Set up the listener.
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let wallet_server = Server {
        ip: addr.ip(),
        port: addr.port(),
    };

    // Create the issuer CA and derive the trust anchors from it.
    let issuer_ca = Ca::generate_issuer_mock_ca().unwrap();
    let issuer_trust_anchors = issuer_ca.to_trust_anchors();

    // Create the WRPAC CA, derive the trust anchor from it
    let wrpac_ca = Ca::generate_wrpac_mock_ca().unwrap();
    let wrpac_trust_anchors = wrpac_ca.to_trust_anchors();

    // Set up the use case with a WRPAC and a bound WRPRC.
    let usecase_keypair = wrpac_ca.generate_wrpac_verifier_mock_with_crl().unwrap();
    let crl_verifier = MockCertificateCrlVerifier::new_for_ca(&wrpac_ca);
    let registration_certificate =
        MockRegistrationCertificate::new_verifier(usecase_keypair.certificate(), request.dcql_query.clone().unwrap());
    let usecases = HashMap::from([(
        USECASE_NAME.to_string(),
        UseCaseSettings {
            session_type_return_url: SessionTypeReturnUrl::SameDevice,
            key_pair: usecase_keypair.into(),
            registration_certificate: RegistrationCertificateEnvelope::from_slice(
                registration_certificate.certificate.as_slice(),
            )
            .unwrap(),
            dcql_query: None,
            return_url_template: None,
            disclosure_base_deep_link: None,
            accept_undetermined_revocation_status: false,
        },
    )])
    .into();

    // Generate a complete configuration for the verifier, including
    // a section for the issuer if that feature is enabled.
    let ws_addr = SocketAddr::new(wallet_server.ip, wallet_server.port);
    let settings = Settings {
        wallet_server,

        internal_server,

        log_requests: true,
        structured_logging: false,
        storage: memory_storage_settings(),
        issuer_trust_anchors,
        wrpac_trust_anchors: TrustAnchors::empty(),
        wrprc_trust_anchors: registration_certificate.trust_anchors.clone(),

        hsm: None,
    };

    let settings = VerifierSettings {
        usecases,
        ephemeral_id_secret: crypto::utils::random_bytes(64).try_into().unwrap(),

        allow_origins: None,

        public_url: format!("http://{ws_addr}/").parse().unwrap(),

        universal_link_base_url: "http://universal.link/".parse().unwrap(),

        server_settings: settings,

        extending_vct_values: None,

        status_list_token_cache_settings: StatusListTokenCacheSettings::default(),
    };

    (
        settings,
        listener,
        issuer_ca,
        wrpac_trust_anchors,
        crl_verifier,
        registration_certificate.trust_anchors,
        registration_certificate.status_list_client,
    )
}

async fn start_wallet_server<S, C>(
    wallet_listener: TcpListener,
    internal_listener: Option<TcpListener>,
    settings: VerifierSettings,
    disclosure_sessions: Arc<S>,
    status_list_client: C,
) where
    S: SessionStore<DisclosureData> + Send + Sync + 'static,
    C: StatusListClient + Sync + 'static,
{
    let public_url = settings.public_url.clone();

    tokio::spawn(async move {
        if let Err(error) = server::serve_with_listeners(
            wallet_listener,
            internal_listener,
            settings,
            None,
            disclosure_sessions,
            status_list_client,
        )
        .await
        {
            println!("Could not start wallet_server: {error:?}");

            process::exit(1);
        }
    });

    wait_for_server(public_url).await;
}

async fn wait_for_server(base_url: BaseUrl) {
    let client = default_reqwest_client_builder()
        .connect_timeout(Duration::from_secs(1))
        .build()
        .unwrap();

    time::timeout(Duration::from_secs(3), async {
        let mut interval = time::interval(Duration::from_millis(100));
        loop {
            interval.tick().await;
            match client
                .get(base_url.join("health"))
                .send()
                .await
                .and_then(|r| r.error_for_status())
            {
                Ok(_) => break,
                Err(error) => tracing::info!("Server not yet up: {error}"),
            }
        }
    })
    .await
    .unwrap();
}

fn internal_url(settings: &VerifierSettings) -> BaseUrl {
    match settings.server_settings.internal_server {
        ServerAuth::ProtectedInternalEndpoint {
            server: Server { ip, port },
            ..
        }
        | ServerAuth::InternalEndpoint(Server { ip, port }) => {
            format!("http://{}/", SocketAddr::new(ip, port)).parse().unwrap()
        }
        ServerAuth::Authentication(_) => settings.public_url.clone(),
    }
}

#[rstest]
#[case(ServerAuth::Authentication(Authentication::ApiKey(String::from("secret_key"))))]
#[case(ServerAuth::ProtectedInternalEndpoint {
    authentication: Authentication::ApiKey(String::from("secret_key")),
    server: Server {
        ip: IpAddr::from_str("127.0.0.1").unwrap(),
        port: 0,
    }
})]
#[case(ServerAuth::InternalEndpoint(Server {
    ip: IpAddr::from_str("127.0.0.1").unwrap(),
    port: 0,
}))]
#[tokio::test]
async fn test_internal_authentication(#[case] mut auth: ServerAuth) {
    let internal_listener = match &mut auth {
        ServerAuth::Authentication(_) => None,
        ServerAuth::ProtectedInternalEndpoint { server, .. } | ServerAuth::InternalEndpoint(server) => {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            server.port = listener.local_addr().unwrap().port();
            Some(listener)
        }
    };

    let (settings, wallet_listener, issuer_ca, _, _, _, _) =
        wallet_server_settings_and_listener(auth, &EXAMPLE_START_DISCLOSURE_REQUEST).await;
    let auth = &settings.server_settings.internal_server;

    let internal_url = internal_url(&settings);

    assert!(settings.server_settings.hsm.is_none());
    start_wallet_server(
        wallet_listener,
        internal_listener,
        settings.clone(),
        Arc::new(MemorySessionStore::default()),
        StatusListClientStub::new(issuer_ca.generate_issuer_status_list_mock().unwrap()),
    )
    .await;

    let client = default_reqwest_client_builder().build().unwrap();

    // check if using no token returns a 401 on the (public) start URL if an API key is used and a 404 otherwise
    // (because it is served on the internal URL)
    let response = client
        .post(settings.public_url.join("disclosure/sessions"))
        .json(LazyLock::force(&EXAMPLE_START_DISCLOSURE_REQUEST))
        .send()
        .await
        .unwrap();

    match auth {
        ServerAuth::Authentication(_) => assert_eq!(response.status(), StatusCode::UNAUTHORIZED),
        _ => assert_eq!(response.status(), StatusCode::NOT_FOUND),
    };

    // check if using no token returns a 401 on the (internal) start URL if an API key is used and a 200 otherwise
    let response = client
        .post(internal_url.join("disclosure/sessions"))
        .json(LazyLock::force(&EXAMPLE_START_DISCLOSURE_REQUEST))
        .send()
        .await
        .unwrap();

    match auth {
        ServerAuth::InternalEndpoint(_) => assert_eq!(response.status(), StatusCode::OK),
        _ => assert_eq!(response.status(), StatusCode::UNAUTHORIZED),
    };

    // check if using a token returns a 200 on the (public) start URL if an API key is used and a 404 otherwise (because
    // it is served on the internal URL)
    let response = client
        .post(settings.public_url.join("disclosure/sessions"))
        .header("Authorization", "Bearer secret_key")
        .json(LazyLock::force(&EXAMPLE_START_DISCLOSURE_REQUEST))
        .send()
        .await
        .unwrap();

    match auth {
        ServerAuth::Authentication(_) => assert_eq!(response.status(), StatusCode::OK),
        _ => assert_eq!(response.status(), StatusCode::NOT_FOUND),
    };

    // check if using a token returns a 200 on the (internal) start URL (even if none is required)
    let response = client
        .post(internal_url.join("disclosure/sessions"))
        .header("Authorization", "Bearer secret_key")
        .json(LazyLock::force(&EXAMPLE_START_DISCLOSURE_REQUEST))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let session_token = response.json::<StartDisclosureResponse>().await.unwrap().session_token;
    let public_disclosed_attributes_url = settings
        .public_url
        .join(&format!("disclosure/sessions/{session_token}/disclosed_attributes"));
    let internal_disclosed_attributes_url =
        internal_url.join(&format!("disclosure/sessions/{session_token}/disclosed_attributes"));

    // check if using no token returns a 401 on the (public) attributes URL if an API key is used and a 404 otherwise
    // (because it is served on the internal URL)
    let response = client
        .get(public_disclosed_attributes_url.clone())
        .json(LazyLock::force(&EXAMPLE_START_DISCLOSURE_REQUEST))
        .send()
        .await
        .unwrap();

    match auth {
        ServerAuth::Authentication(_) => assert_eq!(response.status(), StatusCode::UNAUTHORIZED),
        _ => assert_eq!(response.status(), StatusCode::NOT_FOUND),
    };

    // check if using no token returns a 401 on the (internal) attributes URL if an API key is used and a 400 otherwise
    // (because the session is not yet finished)
    let response = client
        .get(internal_disclosed_attributes_url.clone())
        .json(LazyLock::force(&EXAMPLE_START_DISCLOSURE_REQUEST))
        .send()
        .await
        .unwrap();

    match auth {
        ServerAuth::InternalEndpoint(_) => assert_eq!(response.status(), StatusCode::BAD_REQUEST),
        _ => assert_eq!(response.status(), StatusCode::UNAUTHORIZED),
    };

    // check if using a token returns a 400 on the (public) attributes URL if an API key is used and a 404 otherwise
    // (because it is served on the internal URL)
    let response = client
        .get(public_disclosed_attributes_url)
        .header("Authorization", "Bearer secret_key")
        .json(LazyLock::force(&EXAMPLE_START_DISCLOSURE_REQUEST))
        .send()
        .await
        .unwrap();

    match auth {
        ServerAuth::Authentication(_) => assert_eq!(response.status(), StatusCode::BAD_REQUEST),
        _ => assert_eq!(response.status(), StatusCode::NOT_FOUND),
    };

    // check if using a token returns a 400 on the (internal) attributes URL (because the session is not yet finished)
    let response = client
        .get(internal_disclosed_attributes_url)
        .header("Authorization", "Bearer secret_key")
        .json(LazyLock::force(&EXAMPLE_START_DISCLOSURE_REQUEST))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

async fn test_http_json_error_body(
    response: Response,
    status_code: StatusCode,
    error_type: &str,
) -> HttpJsonErrorBody<String> {
    assert_eq!(response.status(), status_code);

    let body = serde_json::from_slice::<HttpJsonErrorBody<String>>(&response.bytes().await.unwrap())
        .expect("response body should deserialize to HttpJsonErrorBody");

    assert_eq!(body.r#type, error_type);
    assert_eq!(body.status, Some(status_code));

    body
}

#[tokio::test]
async fn test_new_session_parameters_error() {
    let (internal_server, internal_listener) = internal_server_settings_and_listener().await;
    let (settings, wallet_listener, _, _, _, _, _) =
        wallet_server_settings_and_listener(internal_server, &EXAMPLE_START_DISCLOSURE_REQUEST).await;

    let internal_url = internal_url(&settings);

    assert!(settings.server_settings.hsm.is_none());
    start_wallet_server(
        wallet_listener,
        internal_listener,
        settings,
        Arc::new(MemorySessionStore::default()),
        StatusListClientStub::new(
            Ca::generate_issuer_mock_ca()
                .unwrap()
                .generate_issuer_status_list_mock()
                .unwrap(),
        ),
    )
    .await;
    let client = default_reqwest_client_builder().build().unwrap();

    let bad_use_case_request = {
        let mut request = EXAMPLE_START_DISCLOSURE_REQUEST.clone();
        request.usecase = "bad".to_string();
        request
    };

    let bad_return_url_request = {
        let mut request = EXAMPLE_START_DISCLOSURE_REQUEST.clone();
        request.return_url_template = None;
        request
    };

    for request in [bad_use_case_request, bad_return_url_request] {
        let response = client
            .post(internal_url.join("disclosure/sessions"))
            .json(&request)
            .send()
            .await
            .unwrap();

        test_http_json_error_body(response, StatusCode::BAD_REQUEST, "invalid_request").await;
    }
}

#[tokio::test]
async fn test_disclosure_not_found() {
    let (internal_server, internal_listener) = internal_server_settings_and_listener().await;
    let (settings, wallet_listener, _, _, _, _, _) =
        wallet_server_settings_and_listener(internal_server, &EXAMPLE_START_DISCLOSURE_REQUEST).await;

    let internal_url = internal_url(&settings);

    assert!(settings.server_settings.hsm.is_none());
    start_wallet_server(
        wallet_listener,
        internal_listener,
        settings.clone(),
        Arc::new(MemorySessionStore::default()),
        StatusListClientStub::new(
            Ca::generate_issuer_mock_ca()
                .unwrap()
                .generate_issuer_status_list_mock()
                .unwrap(),
        ),
    )
    .await;

    let client = default_reqwest_client_builder().build().unwrap();

    // check if a non-existent token returns a 404 on the status URL
    let status_url = settings.public_url.join("disclosure/sessions/nonexistent_session");
    let response = client.get(status_url).send().await.unwrap();

    test_http_json_error_body(response, StatusCode::NOT_FOUND, "unknown_session").await;

    // check if a non-existent token returns a 404 on the cancel URL
    let cancel_url = settings.public_url.join("disclosure/sessions/nonexistent_session");
    let response = client.delete(cancel_url).send().await.unwrap();

    test_http_json_error_body(response, StatusCode::NOT_FOUND, "unknown_session").await;

    // check if a non-existent token returns a 404 on the disclosed_attributes URL
    let response = client
        .get(internal_url.join("disclosure/sessions/nonexistent_session/disclosed_attributes"))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    test_http_json_error_body(response, StatusCode::NOT_FOUND, "unknown_session").await;

    // As to `request_uri` which is invoked by the wallet: this endpoint can only be invoked with a valid
    // ephemeral ID token over the session token, which the server normally hands out at the status endpoint.
    // But the server will not hand out such a token for a session token that does not refer to an existing session.
    // So getting a 404 from this endpoint is not possible, i.e. will not be happening in production scenarios,
    // so there is no need to test this case here.
}

fn format_status_url(public_url: &BaseUrl, session_token: &SessionToken, session_type: Option<SessionType>) -> Url {
    let mut status_url = public_url.join(&format!("disclosure/sessions/{session_token}"));

    if let Some(session_type) = session_type {
        let status_query = serde_qs::to_string(&StatusParams {
            session_type: Some(session_type),
        })
        .unwrap();
        status_url.set_query(status_query.as_str().into());
    }

    status_url
}

async fn get_status_ok(client: &Client, status_url: Url) -> StatusResponse {
    let response = client.get(status_url.clone()).send().await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    response.json::<StatusResponse>().await.unwrap()
}

async fn start_disclosure<S>(
    disclosure_sessions: Arc<S>,
    request: &StartDisclosureRequest,
) -> (
    VerifierSettings,
    Client,
    SessionToken,
    BaseUrl,
    Ca,
    TrustAnchors,
    MockCertificateCrlVerifier,
    TrustAnchors,
    StaticStatusListClient,
)
where
    S: SessionStore<DisclosureData> + Send + Sync + 'static,
{
    let (internal_server, internal_listener) = internal_server_settings_and_listener().await;
    let (
        settings,
        wallet_listener,
        issuer_ca,
        rp_trust_anchor,
        crl_verifier,
        registration_certificate_trust_anchors,
        registration_certificate_status_list_client,
    ) = wallet_server_settings_and_listener(internal_server, request).await;

    let internal_url = internal_url(&settings);
    assert!(settings.server_settings.hsm.is_none());
    start_wallet_server(
        wallet_listener,
        internal_listener,
        settings.clone(),
        disclosure_sessions,
        StatusListClientStub::new(issuer_ca.generate_pid_issuer_status_list_mock().unwrap()),
    )
    .await;

    // Create a new disclosure session, which should return 200.
    let client = default_reqwest_client_builder().build().unwrap();
    let response = client
        .post(internal_url.join("disclosure/sessions"))
        .json(request)
        .send()
        .await
        .unwrap();

    let disclosure_response = response.json::<StartDisclosureResponse>().await.unwrap();

    (
        settings,
        client,
        disclosure_response.session_token,
        internal_url,
        issuer_ca,
        rp_trust_anchor,
        crl_verifier,
        registration_certificate_trust_anchors,
        registration_certificate_status_list_client,
    )
}

#[tokio::test]
async fn test_disclosure_missing_session_type() {
    let (settings, client, session_token, _, _, _, _, _, _) = start_disclosure(
        Arc::new(MemorySessionStore::default()),
        &EXAMPLE_START_DISCLOSURE_REQUEST,
    )
    .await;

    // Check if requesting the session status without a session_type returns a 200, but without the universal link.
    let status_url = format_status_url(&settings.public_url, &session_token, None);

    assert_matches!(
        get_status_ok(&client, status_url).await,
        StatusResponse::Created { ul: None }
    );
}

#[tokio::test]
async fn test_disclosure_cancel() {
    let (settings, client, session_token, internal_url, _, _, _, _, _) = start_disclosure(
        Arc::new(MemorySessionStore::default()),
        &EXAMPLE_START_DISCLOSURE_REQUEST,
    )
    .await;

    // Fetching the status should return OK and be in the Created state.
    let status_url = format_status_url(&settings.public_url, &session_token, Some(SessionType::SameDevice));

    assert_matches!(
        get_status_ok(&client, status_url.clone()).await,
        StatusResponse::Created { ul: Some(_) }
    );

    // Cancel the newly created session, which should return 204 and no body.
    let cancel_url = settings
        .public_url
        .join(&format!("disclosure/sessions/{session_token}"));
    let response = client.delete(cancel_url).send().await.unwrap();

    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(response.content_length(), Some(0));

    // Fetching the status should return OK and be in the Cancelled state.
    assert_matches!(get_status_ok(&client, status_url).await, StatusResponse::Cancelled);

    // Cancelling the session again should return a 400.
    let cancel_url = settings
        .public_url
        .join(&format!("disclosure/sessions/{session_token}"));
    let response = client.delete(cancel_url).send().await.unwrap();

    test_http_json_error_body(response, StatusCode::BAD_REQUEST, "session_state").await;

    // The disclosed attributes endpoint should also return a 400 and the response
    // body should include information about the session being cancelled.
    let disclosed_attributes_url = internal_url.join(&format!(
        "disclosure/sessions/{}/disclosed_attributes",
        session_token.as_ref()
    ));

    let response = client.get(disclosed_attributes_url).send().await.unwrap();

    let error_body = test_http_json_error_body(response, StatusCode::BAD_REQUEST, "session_state").await;
    itertools::assert_equal(error_body.extra.keys(), ["session_status"]);
    assert_eq!(
        error_body.extra.get("session_status").unwrap(),
        &serde_json::Value::from("CANCELLED")
    );
}

async fn test_disclosure_expired<S>(timeouts: SessionStoreTimeouts, session_store: S, mock_time: &RwLock<DateTime<Utc>>)
where
    S: SessionStore<DisclosureData> + Send + Sync + 'static,
{
    let session_store = Arc::new(session_store);
    let (settings, client, session_token, internal_url, _, _, _, _, _) =
        start_disclosure(session_store.clone(), &EXAMPLE_START_DISCLOSURE_REQUEST).await;

    // Fetch the status, this should return OK and be in the Created state.
    let status_url = format_status_url(&settings.public_url, &session_token, Some(SessionType::SameDevice));
    assert_matches!(
        get_status_ok(&client, status_url.clone()).await,
        StatusResponse::Created { ul: Some(_) }
    );

    // Fetching the disclosed attributes should return 400, since the session is not finished.
    let disclosed_attributes_url =
        internal_url.join(&format!("disclosure/sessions/{session_token}/disclosed_attributes"));
    let response = client.get(disclosed_attributes_url.clone()).send().await.unwrap();

    test_http_json_error_body(response, StatusCode::BAD_REQUEST, "session_state").await;

    // Advance the clock just enough so that session expiry will have occurred.
    let expiry_time = Utc::now() + timeouts.expiration;
    *mock_time.write() = expiry_time;

    // Call cleanup manually
    session_store.cleanup().await.unwrap();

    // Fetching the status should return OK and be in the Expired state.
    assert_matches!(
        get_status_ok(&client, status_url.clone()).await,
        StatusResponse::Expired
    );

    // Fetching the disclosed attributes should still return 400, since the session did not succeed.
    let response = client.get(disclosed_attributes_url.clone()).send().await.unwrap();

    test_http_json_error_body(response, StatusCode::BAD_REQUEST, "session_state").await;

    // Advance the clock again so that the expired session will be purged.
    *mock_time.write() = expiry_time + timeouts.failed_deletion + Duration::from_millis(1);

    // Call cleanup manually
    session_store.cleanup().await.unwrap();

    // Both the status and disclosed attribute requests should now return 404.
    let response = client.get(status_url).send().await.unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    let response = client.get(disclosed_attributes_url).send().await.unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_disclosure_expired_memory() {
    let storage = memory_storage_settings();

    let timeouts = SessionStoreTimeouts::from(&storage);
    let time_generator = MockTimeGenerator::default();
    let mock_time = Arc::clone(&time_generator.time);
    let session_store = MemorySessionStore::new_with_time(timeouts, time_generator);

    // The `MemorySessionStore` performs cleanup instantly, so we simply pass
    // an already completed future as the cleanup awaiter in the closure.
    test_disclosure_expired(timeouts, session_store, mock_time.as_ref()).await;
}

#[cfg(feature = "db_test")]
mod db_test {
    use std::sync::Arc;

    use db_test::DbSetup;
    use db_test::connection_from_url;
    use openid4vc::server_state::SessionStoreTimeouts;
    use server_utils::store::postgres::PostgresSessionStore;
    use utils::generator::mock::MockTimeGenerator;

    use super::test_disclosure_expired;

    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn test_disclosure_expired_postgres() {
        let db_setup = DbSetup::create().await;
        let timeouts = SessionStoreTimeouts::default();
        let time_generator = MockTimeGenerator::default();
        let mock_time = Arc::clone(&time_generator.time);
        let connection = connection_from_url(db_setup.verification_server_url()).await;
        let session_store = PostgresSessionStore::new_with_time(connection, timeouts, time_generator);

        test_disclosure_expired(timeouts, session_store, mock_time.as_ref()).await;
    }
}

fn pid_start_disclosure_request(format: Format) -> StartDisclosureRequest {
    let query = match format {
        Format::MsoMdoc => Query::new_mock_mdoc_pid_example(),
        Format::SdJwt => Query::new_mock_sd_jwt_pid_example(),
    };

    StartDisclosureRequest {
        usecase: USECASE_NAME.to_string(),
        dcql_query: Some(query),
        return_url_template: Some("https://return.url/{session_token}".parse().unwrap()),
    }
}

fn prepare_example_credential_payload(
    format: Format,
    issuer_ca: &Ca,
    wscd: &DisclosureMockRemoteWscd,
) -> (CredentialPayload, KeyPair, String, NormalizedTypeMetadata) {
    let payload_preview = match format {
        Format::MsoMdoc => CredentialContents::nl_pid_mdoc_example(&MockTimeGenerator::default()),
        Format::SdJwt => CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
    };
    let metadata = NormalizedTypeMetadata::nl_pid_example();

    let issuer_keypair = issuer_ca.generate_pid_issuer_mock().unwrap();

    // Generate a new private key and use that and the issuer key to sign the Mdoc.
    let holder_privkey = wscd.create_random_key();
    let payload = CredentialPayload::from_contents_unvalidated(
        payload_preview,
        Utc::now(),
        &PublicKeyRef::from(holder_privkey.verifying_key()),
        Some(Integrity::from("")),
        Some(StatusListClaim::new_mock()),
    )
    .unwrap();

    (payload, issuer_keypair, holder_privkey.identifier, metadata)
}

fn prepare_example_mdoc_mock(issuer_ca: &Ca, wscd: &DisclosureMockRemoteWscd) -> (Mdoc, String) {
    let (credential_payload, issuer_keypair, holder_privkey_identifier, _) =
        prepare_example_credential_payload(Format::MsoMdoc, issuer_ca, wscd);
    let (issuer_signed, mso) = credential_payload
        .into_signed_mdoc(&issuer_keypair)
        .now_or_never()
        .unwrap()
        .unwrap();

    (Mdoc::new_unverified(mso, issuer_signed), holder_privkey_identifier)
}

fn prepare_example_sd_jwt_mock(issuer_ca: &Ca, wscd: &DisclosureMockRemoteWscd) -> (SignedSdJwt, String) {
    let (credential_payload, issuer_keypair, holder_privkey_identifier, metadata) =
        prepare_example_credential_payload(Format::SdJwt, issuer_ca, wscd);
    let sd_jwt = credential_payload
        .into_signed_sd_jwt(Some(&metadata), &issuer_keypair)
        .now_or_never()
        .unwrap()
        .unwrap();

    (sd_jwt, holder_privkey_identifier)
}

async fn perform_full_disclosure(
    session_type: SessionType,
    format: Format,
) -> (Client, SessionToken, BaseUrl, Option<Url>) {
    // Start the verification_server and create a disclosure request.
    let (
        settings,
        client,
        session_token,
        internal_url,
        issuer_ca,
        rp_trust_anchor,
        crl_verifier,
        registration_certificate_trust_anchors,
        registration_certificate_status_list_client,
    ) = start_disclosure(
        Arc::new(MemorySessionStore::default()),
        &pid_start_disclosure_request(format),
    )
    .await;

    // Fetching the status should return OK, be in the Created state and include a universal link.
    let status_url = format_status_url(&settings.public_url, &session_token, Some(session_type));

    let StatusResponse::Created { ul: Some(ul) } = get_status_ok(&client, status_url.clone()).await else {
        panic!("session should be in CREATED state and a universal link should be provided")
    };

    // Use the query portion of the universal link to have holder code contact the wallet_sever and start disclosure.
    // This should result in a proposal to disclosure for the holder.
    let request_uri_query = ul.as_ref().query().unwrap().to_string();
    let uri_source = match session_type {
        SessionType::SameDevice => DisclosureUriSource::Link,
        SessionType::CrossDevice => DisclosureUriSource::QrCode,
    };
    let disclosure_client = VpDisclosureClient::new(
        HttpVpMessageClient::new(HttpClient::try_new(default_reqwest_client_builder()).unwrap()),
        crl_verifier,
        registration_certificate_status_list_client,
    );
    let disclosure_session = disclosure_client
        .start(
            &request_uri_query,
            uri_source,
            DisclosureTrustAnchors {
                wrpac: &rp_trust_anchor,
                wrprc: &registration_certificate_trust_anchors,
            },
        )
        .await
        .expect("disclosure session should start at client side");

    // The status endpoint should now respond that the session is in the WaitingForResponse state.
    assert_matches!(
        get_status_ok(&client, status_url.clone()).await,
        StatusResponse::WaitingForResponse
    );

    // Have the holder actually disclosure the example attributes to the verification_server,
    // after which the status endpoint should report that the session is Done.
    let wscd = DisclosureMockRemoteWscd::default();

    let attestations = disclosure_session
        .credential_requests()
        .as_ref()
        .iter()
        .map(|request| {
            let attestations = match format {
                Format::MsoMdoc => {
                    let (mdoc, holder_privkey_identifier) = prepare_example_mdoc_mock(&issuer_ca, &wscd);
                    let RequestedClaimPaths::MsoMdoc(paths) = request.requested_claim_paths() else {
                        panic!("credential request should be for an mdoc");
                    };
                    let partial_mdoc = PartialMdoc::try_new(mdoc, &paths).unwrap();

                    DisclosableAttestations::MsoMdoc(vec_nonempty![(partial_mdoc, holder_privkey_identifier)])
                }
                Format::SdJwt => {
                    let (sd_jwt, key_id) = prepare_example_sd_jwt_mock(&issuer_ca, &wscd);
                    let NormalizedCredentialRequest::SdJwt { claims, .. } = request else {
                        panic!("expected an SD-JWT credential request");
                    };
                    let presentation = claims
                        .iter()
                        .try_fold(sd_jwt.into_verified().into_presentation_builder(), |builder, claim| {
                            builder.disclose(&claim.path)
                        })
                        .and_then(|builder| builder.finish())
                        .expect("the verifier's test request should match the example credential");

                    DisclosableAttestations::SdJwt(vec_nonempty![(presentation, key_id)])
                }
            };

            (request.id().clone(), attestations)
        })
        .collect::<HashMap<_, _>>();

    let return_url = disclosure_session
        .disclose(attestations.try_into().unwrap(), &wscd, &MockTimeGenerator::default())
        .await
        .expect("should disclose attributes successfully");

    assert_matches!(get_status_ok(&client, status_url).await, StatusResponse::Done);

    (client, session_token, internal_url, return_url)
}

fn check_example_disclosed_attributes(disclosed_attributes: &UniqueIdVec<DisclosedAttestations>, format: Format) {
    assert_eq!(disclosed_attributes.len().get(), 1);
    let attestations = &disclosed_attributes.as_ref().iter().exactly_one().unwrap().attestations;

    let expected_attestation_type = pid_attestation_type(format);
    itertools::assert_equal(
        attestations
            .iter()
            .map(|attestation| attestation.attestation_type.as_str()),
        [expected_attestation_type],
    );

    let attributes = &attestations
        .iter()
        .find(|attestation| attestation.attestation_type == expected_attestation_type)
        .unwrap()
        .attributes;

    match (format, attributes) {
        (Format::MsoMdoc, DisclosedAttributes::MsoMdoc(attributes)) => {
            itertools::assert_equal(attributes.keys(), [PID_MDOC_DOCTYPE]);

            let bsn_value = attributes.get(PID_MDOC_DOCTYPE).unwrap().get("bsn").unwrap();
            assert_eq!(bsn_value.to_string(), "999991772");
        }
        (Format::SdJwt, DisclosedAttributes::SdJwt(attributes)) => {
            let bsn_value = attributes
                .get(&vec_nonempty![ClaimPath::SelectByKey("bsn".to_string())])
                .unwrap()
                .unwrap();
            assert_eq!(bsn_value.to_string(), "999991772");
        }
        _ => panic!("incorrect credential format received"),
    }
}

#[rstest]
#[tokio::test]
async fn test_disclosed_attributes_without_nonce(#[values(Format::MsoMdoc, Format::SdJwt)] format: Format) {
    let (client, session_token, internal_url, _) = perform_full_disclosure(SessionType::CrossDevice, format).await;

    // Check if the disclosed attributes endpoint returns a 200 for the session, with the attributes.
    let disclosed_attributes_url = internal_url.join(&format!(
        "disclosure/sessions/{}/disclosed_attributes",
        session_token.as_ref()
    ));

    let response = client.get(disclosed_attributes_url).send().await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    // Check the disclosed attributes against the example attributes.
    let disclosed_attributes = response.json::<UniqueIdVec<DisclosedAttestations>>().await.unwrap();

    check_example_disclosed_attributes(&disclosed_attributes, format);
}

#[rstest]
#[tokio::test]
async fn test_disclosed_attributes_with_nonce(#[values(Format::MsoMdoc, Format::SdJwt)] format: Format) {
    let (client, session_token, internal_url, return_url) =
        perform_full_disclosure(SessionType::SameDevice, format).await;

    // Check if the disclosed attributes endpoint returns a 400 error when
    // requesting the attributes without a nonce or with an incorrect nonce.
    let mut disclosed_attributes_url = internal_url.join(&format!(
        "disclosure/sessions/{}/disclosed_attributes",
        session_token.as_ref()
    ));

    let response = client.get(disclosed_attributes_url.clone()).send().await.unwrap();

    test_http_json_error_body(response, StatusCode::UNAUTHORIZED, "nonce").await;

    let mut disclosed_attributes_url_incorrect_nonce = disclosed_attributes_url.clone();
    disclosed_attributes_url_incorrect_nonce
        .query_pairs_mut()
        .append_pair("nonce", "incorrect");
    let response = client
        .get(disclosed_attributes_url_incorrect_nonce)
        .send()
        .await
        .unwrap();

    test_http_json_error_body(response, StatusCode::UNAUTHORIZED, "nonce").await;

    // Check if the disclosed attributes endpoint returns a 200 for the session,
    // with the attributes, when we include the nonce from the return URL.
    let nonce = return_url
        .expect("a same-device disclosure session should produce a return URL")
        .query_pairs()
        .find_map(|(key, value)| (key == "nonce").then_some(value.into_owned()))
        .unwrap();
    disclosed_attributes_url.query_pairs_mut().append_pair("nonce", &nonce);

    let response = client.get(disclosed_attributes_url).send().await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    // Check the disclosed attributes against the example attributes.
    let disclosed_attributes = response.json::<UniqueIdVec<DisclosedAttestations>>().await.unwrap();

    check_example_disclosed_attributes(&disclosed_attributes, format);
}

#[tokio::test]
async fn test_disclosed_attributes_failed_session() {
    // Start the verification_server and create a disclosure request.
    let (
        settings,
        client,
        session_token,
        internal_url,
        issuer_ca,
        rp_trust_anchor,
        crl_verifier,
        registration_certificate_trust_anchors,
        registration_certificate_status_list_client,
    ) = start_disclosure(
        Arc::new(MemorySessionStore::default()),
        &EXAMPLE_START_DISCLOSURE_REQUEST,
    )
    .await;

    // Fetching the status should return OK, be in the Created state and include a universal link.
    let status_url = format_status_url(&settings.public_url, &session_token, Some(SessionType::CrossDevice));

    let StatusResponse::Created { ul: Some(ul) } = get_status_ok(&client, status_url.clone()).await else {
        panic!("session should be in CREATED state and a universal link should be provided")
    };

    let request_uri_query = ul.as_ref().query().unwrap().to_string();
    let disclosure_client = VpDisclosureClient::new(
        HttpVpMessageClient::new(HttpClient::try_new(default_reqwest_client_builder()).unwrap()),
        crl_verifier,
        registration_certificate_status_list_client,
    );
    let disclosure_session = disclosure_client
        .start(
            &request_uri_query,
            DisclosureUriSource::QrCode,
            DisclosureTrustAnchors {
                wrpac: &rp_trust_anchor,
                wrprc: &registration_certificate_trust_anchors,
            },
        )
        .await
        .expect("disclosure session should start at client side");

    // Disclose the expired attestation from the examples in the ISO specification.
    let mdoc = Mdoc::new_example_resigned(&issuer_ca).await;
    assert_eq!(disclosure_session.credential_requests().as_ref().len(), 1);
    let RequestedClaimPaths::MsoMdoc(paths) = disclosure_session
        .credential_requests()
        .as_ref()
        .first()
        .unwrap()
        .requested_claim_paths()
    else {
        panic!("credential request should be for an mdoc");
    };
    let partial_mdoc = PartialMdoc::try_new(mdoc, &paths).unwrap();

    disclosure_session
        .disclose(
            HashMap::from([(
                CredentialQuery::new_mock_mdoc_iso_example().id,
                DisclosableAttestations::MsoMdoc(vec_nonempty![(partial_mdoc, EXAMPLE_KEY_IDENTIFIER.to_string())]),
            )])
            .try_into()
            .unwrap(),
            &DisclosureMockRemoteWscd::new_example(),
            &MockTimeGenerator::default(),
        )
        .await
        .expect_err("disclosing attributes should result in an error");

    // Check that the disclosed attributes endpoint now returns a 400 error and that the response
    // body contains information that the session has FAILED, as well as the reason why.
    let disclosed_attributes_url = internal_url.join(&format!(
        "disclosure/sessions/{}/disclosed_attributes",
        session_token.as_ref()
    ));

    let response = client.get(disclosed_attributes_url).send().await.unwrap();

    let error_body = test_http_json_error_body(response, StatusCode::BAD_REQUEST, "session_state").await;
    itertools::assert_equal(error_body.extra.keys().sorted(), ["session_error", "session_status"]);
    assert_eq!(
        error_body.extra.get("session_status").unwrap(),
        &serde_json::Value::from("FAILED")
    );
    // Simply check for the presence of the word "expired" to avoid fully matching the error string.
    assert!(
        error_body
            .extra
            .get("session_error")
            .unwrap()
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("expired")
    );
}
