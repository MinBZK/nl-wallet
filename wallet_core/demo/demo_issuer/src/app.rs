use std::collections::HashMap;
use std::sync::Arc;
use std::sync::LazyLock;

use askama::Template;
use askama_web::WebTemplate;
use attestation_data::attributes::Attribute;
use attestation_data::attributes::Attributes;
use axum::Json;
use axum::Router;
use axum::extract::Path;
use axum::extract::State;
use axum::handler::HandlerWithoutStateExt;
use axum::http::StatusCode;
use axum::middleware;
use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::get;
use axum::routing::post;
use chrono::Datelike;
use chrono::Utc;
use demo_utils::WALLET_WEB_CSS_SHA256;
use demo_utils::WALLET_WEB_JS_SHA256;
use demo_utils::disclosure::DemoDisclosedAttestations;
use http_utils::health::create_health_router;
use http_utils::reqwest::default_reqwest_client_builder;
use http_utils::urls::BaseUrl;
use http_utils::urls::disclosure_based_issuance_base_uri;
use indexmap::IndexMap;
use itertools::Itertools;
use language_tags::LanguageTag;
use oauth::issuer_identifier::IssuerIdentifier;
use openid4vc::credential_offer::CredentialOffer;
use openid4vc::credential_offer::CredentialOfferContainer;
use openid4vc::issuable_document::IssuableDocument;
use openid4vc::metadata::issuer_metadata::CredentialConfigurationId;
use openid4vc::openid4vp::ClientId;
use openid4vc::openid4vp::VpRequestUri;
use openid4vc::openid4vp::VpRequestUriMethod;
use openid4vc::openid4vp::VpRequestUriObject;
use openid4vc::transaction_code::TransactionCode;
use openid4vc::transaction_code::TransactionCodeLength;
use openid4vc::transaction_code::TransactionCodeParameters;
use openid4vc::transaction_code::string::Description;
use openid4vc::transaction_code::string::TextCode;
use openid4vc::verifier::SessionType;
use openid4vc::verifier::VerifierUrlParameters;
use pacf_issuance_server::offer::OfferRequest;
use pacf_issuance_server::offer::OfferResponse;
use rand::Rng;
use rand::RngExt;
use server_utils::log_requests::log_request_response;
use strum::IntoEnumIterator;
use tower::ServiceBuilder;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;
use url::Url;
use utils::path::prefix_local_path;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_at_least::VecNonEmptyUnique;
use web_utils::error::Result;
use web_utils::headers::set_content_security_policy;
use web_utils::headers::set_static_cache_control;
use web_utils::language::LANGUAGE_JS_SHA256;
use web_utils::language::Language;

use crate::settings::IssuableDocumentTemplate;
use crate::settings::Settings;
use crate::settings::Usecase;
use crate::translations::TRANSLATIONS;
use crate::translations::Words;

struct ApplicationState {
    usecases: HashMap<String, Usecase>,
    issuance_server_url: BaseUrl,
    pacf_issuance_server_url: BaseUrl,
    acf_demo_issuer_url: IssuerIdentifier,
    universal_link_base_url: BaseUrl,
    help_base_url: BaseUrl,
}

// Bundled CSS constants - placeholders in dev mode, full bundles in release mode.
// In dev mode, CSS is served from the filesystem via ServeDir.
pub const HOUSING_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/housing.css"));
pub const INSURANCE_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/insurance.css"));
pub const UNIVERSITY_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/university.css"));
pub const LOYALTY_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/loyalty.css"));
pub const MUSEUM_MAANDKAART_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/museum_maandkaart.css"));
pub const MDL_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/mdl.css"));
pub const MVC_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/mvc.css"));
pub const DEZI_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/dezi.css"));

static CSP_HEADER: LazyLock<String> = LazyLock::new(|| {
    let script_src = format!("'sha256-{}' 'sha256-{}'", *LANGUAGE_JS_SHA256, *WALLET_WEB_JS_SHA256);
    let style_src = format!("'self' 'sha256-{}'", *WALLET_WEB_CSS_SHA256);

    format!(
        "default-src 'self'; script-src {script_src}; style-src {style_src}; img-src 'self' data:; font-src 'self' \
         data:; form-action 'self'; frame-ancestors 'none'; object-src 'none'; base-uri 'none';"
    )
});

pub fn create_routers(settings: Settings) -> (Router, Router) {
    let application_state = Arc::new(ApplicationState {
        usecases: settings.usecases,
        issuance_server_url: settings.issuance_server_url,
        pacf_issuance_server_url: settings.pacf_issuance_server_url,
        acf_demo_issuer_url: settings.acf_demo_issuer_url,
        universal_link_base_url: settings.universal_link_base_url,
        help_base_url: settings.help_base_url,
    });

    let app = Router::new().route("/{usecase}/", get(usecase));

    // In release mode, serve bundled CSS from route handlers.
    // In debug mode, CSS is served from the filesystem via the ServeDir fallback.
    #[cfg(not(debug_assertions))]
    let app = app
        .route(
            "/static/css/housing.css",
            get(|h: axum::http::HeaderMap| async move { web_utils::css::serve_bundled_css(&h, HOUSING_CSS) }),
        )
        .route(
            "/static/css/insurance.css",
            get(|h: axum::http::HeaderMap| async move { web_utils::css::serve_bundled_css(&h, INSURANCE_CSS) }),
        )
        .route(
            "/static/css/university.css",
            get(|h: axum::http::HeaderMap| async move { web_utils::css::serve_bundled_css(&h, UNIVERSITY_CSS) }),
        )
        .route(
            "/static/css/loyalty.css",
            get(|h: axum::http::HeaderMap| async move { web_utils::css::serve_bundled_css(&h, LOYALTY_CSS) }),
        )
        .route(
            "/static/css/museum_maandkaart.css",
            get(|h: axum::http::HeaderMap| async move { web_utils::css::serve_bundled_css(&h, MUSEUM_MAANDKAART_CSS) }),
        )
        .route(
            "/static/css/mdl.css",
            get(|h: axum::http::HeaderMap| async move { web_utils::css::serve_bundled_css(&h, MDL_CSS) }),
        )
        .route(
            "/static/css/mvc.css",
            get(|h: axum::http::HeaderMap| async move { web_utils::css::serve_bundled_css(&h, MVC_CSS) }),
        )
        .route(
            "/static/css/dezi.css",
            get(|h: axum::http::HeaderMap| async move { web_utils::css::serve_bundled_css(&h, DEZI_CSS) }),
        );

    let mut app = app
        .fallback_service(
            ServiceBuilder::new()
                .layer(middleware::from_fn(set_static_cache_control))
                .service(
                    ServeDir::new(prefix_local_path(std::path::Path::new("assets")))
                        .not_found_service({ StatusCode::NOT_FOUND }.into_service()),
                ),
        )
        .with_state(Arc::clone(&application_state))
        .layer(TraceLayer::new_for_http())
        .layer(middleware::from_fn(|req, next| {
            set_content_security_policy(req, next, &CSP_HEADER)
        }));

    let attestation_router = Router::new()
        .route("/{usecase}/", post(attestation))
        .with_state(application_state)
        .layer(TraceLayer::new_for_http());

    if settings.log_requests {
        app = app.layer(axum::middleware::from_fn(log_request_response));
    }

    (app.merge(create_health_router([])), attestation_router)
}

struct BaseTemplate<'a> {
    selected_lang: Language,
    trans: &'a Words<'a>,
    available_languages: &'a [Language],
    language_js_sha256: &'a str,
}

#[derive(Template, WebTemplate)]
#[template(path = "usecase/usecase.askama", escape = "html", ext = "html")]
struct UsecaseTemplate<'a> {
    usecase: &'a str,
    same_device_ul: Url,
    cross_device_ul: Url,
    transaction_code: Option<&'a str>,
    help_base_url: Url,
    wallet_web_sha256: &'a str,
    base: BaseTemplate<'a>,
}

fn disclosure_based_issuance_universal_links(
    issuance_server_url: &BaseUrl,
    usecase: &str,
    universal_link_base: &BaseUrl,
    client_id: &str,
) -> HashMap<SessionType, Url> {
    let client_id: ClientId = client_id
        .parse()
        .expect("configured demo issuer client_id must be a valid OpenID4VP client_id");

    SessionType::iter()
        .map(|session_type| {
            let params = serde_qs::to_string(&VerifierUrlParameters {
                session_type,
                ephemeral_id_params: None,
            })
            .unwrap();

            let mut issuance_server_url = issuance_server_url.join(&format!("/disclosure/{usecase}/request_uri"));
            issuance_server_url.set_query(Some(&params));

            let query = serde_qs::to_string(&VpRequestUri {
                client_id: client_id.clone(),
                object: VpRequestUriObject::AsReference {
                    request_uri: issuance_server_url.try_into().unwrap(),
                    request_uri_method: Some(VpRequestUriMethod::POST),
                },
            })
            .unwrap();

            let mut uri = disclosure_based_issuance_base_uri(universal_link_base).into_inner();
            uri.set_query(Some(&query));
            (session_type, uri)
        })
        .collect::<HashMap<_, _>>()
}

async fn usecase(
    State(state): State<Arc<ApplicationState>>,
    Path(usecase_id): Path<String>,
    language: Language,
) -> Result<Response> {
    let Some(usecase) = state.usecases.get(&usecase_id) else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };

    Ok(match usecase {
        Usecase::PreAuthorized {
            has_transaction_code,
            data,
        } => {
            let data = data.clone();
            pre_authorized_usecase(
                &state.pacf_issuance_server_url,
                &usecase_id,
                language,
                *has_transaction_code,
                &data,
                state.help_base_url.clone().into_inner(),
            )
            .await?
        }
        Usecase::DisclosureBased { client_id, .. } => {
            let client_id = client_id.clone();
            disclosure_based_usecase(
                &state.issuance_server_url,
                &usecase_id,
                &state.universal_link_base_url,
                language,
                &client_id,
                state.help_base_url.clone().into_inner(),
            )
        }
        Usecase::AuthorizationCode {
            credential_configuration_ids,
            issuer_state,
        } => authorization_code_usecase(
            &state.acf_demo_issuer_url,
            &usecase_id,
            credential_configuration_ids,
            issuer_state.as_deref(),
            language,
            state.help_base_url.clone().into_inner(),
        ),
    })
}

/// Builds a static authorization-code credential offer for the acf_demo_issuer and renders it as a QR.
///
/// Unlike [`pre_authorized_usecase`], this makes no request to any issuer: the auth-code offer carries
/// no secret and no per-session code, so it can be constructed locally from configuration and the same
/// QR serves every wallet (each binds to its own session via PKCE during `/authorize`).
fn authorization_code_usecase(
    acf_demo_issuer_url: &IssuerIdentifier,
    usecase_id: &str,
    credential_configuration_ids: &VecNonEmptyUnique<CredentialConfigurationId>,
    issuer_state: Option<&str>,
    selected_lang: Language,
    help_base_url: Url,
) -> Response {
    // The issuer identifies the usecase by `issuer_state`; default it to this usecase's id.
    let issuer_state = issuer_state.unwrap_or(usecase_id).to_string();

    let offer = CredentialOffer::new_authorization(
        acf_demo_issuer_url.clone(),
        credential_configuration_ids.clone(),
        Some(issuer_state),
    );
    let offer_url = CredentialOfferContainer::new_offer(offer).to_credential_offer_url();

    UsecaseTemplate {
        usecase: usecase_id,
        same_device_ul: offer_url.clone(),
        cross_device_ul: offer_url,
        transaction_code: None,
        help_base_url,
        wallet_web_sha256: &WALLET_WEB_JS_SHA256,
        base: BaseTemplate {
            selected_lang,
            trans: &TRANSLATIONS[selected_lang],
            available_languages: &Language::iter().collect_vec(),
            language_js_sha256: &LANGUAGE_JS_SHA256,
        },
    }
    .into_response()
}

fn disclosure_based_usecase(
    issuance_server_url: &BaseUrl,
    usecase: &str,
    universal_link_base_url: &BaseUrl,
    selected_lang: Language,
    client_id: &str,
    help_base_url: Url,
) -> Response {
    let universal_links =
        disclosure_based_issuance_universal_links(issuance_server_url, usecase, universal_link_base_url, client_id);
    UsecaseTemplate {
        usecase,
        same_device_ul: universal_links.get(&SessionType::SameDevice).unwrap().to_owned(),
        cross_device_ul: universal_links.get(&SessionType::CrossDevice).unwrap().to_owned(),
        transaction_code: None,
        help_base_url,
        wallet_web_sha256: &WALLET_WEB_JS_SHA256,
        base: BaseTemplate {
            selected_lang,
            trans: &TRANSLATIONS[selected_lang],
            available_languages: &Language::iter().collect_vec(),
            language_js_sha256: &LANGUAGE_JS_SHA256,
        },
    }
    .into_response()
}

const TRANSACTION_CODE_LENGTH: usize = 6;
const TRANSACTION_CODE_DESCRIPTION_EN: &str = "Enter the code that is shown on the website.";
const TRANSACTION_CODE_DESCRIPTION_NL: &str = "Voer de code in die op de website getoond wordt.";

/// Generate a random code of 6 uppercase ASCII letters.
fn random_text_transaction_code(rng: &mut impl Rng) -> TextCode {
    let code = (0..TRANSACTION_CODE_LENGTH)
        .map(|_| rng.random_range('A'..='Z'))
        .collect();

    TextCode::try_new(code).expect("random uppercase ASCII letters should be a valid text transaction code")
}

fn transaction_code_parameters(code: TextCode) -> TransactionCodeParameters {
    let language_tag = |tag: &str| LanguageTag::parse(tag).expect("hardcoded language tag should be valid");
    let description =
        |text: &str| Description::try_new(text.to_string()).expect("hardcoded description should be valid");

    TransactionCodeParameters {
        code: TransactionCode::Text { code },
        length_type: TransactionCodeLength::Static,
        descriptions: HashMap::from([
            (language_tag("en"), description(TRANSACTION_CODE_DESCRIPTION_EN)),
            (language_tag("nl"), description(TRANSACTION_CODE_DESCRIPTION_NL)),
        ]),
        // Use the English description as fallback.
        fallback_description: description(TRANSACTION_CODE_DESCRIPTION_EN),
    }
}

async fn pre_authorized_usecase(
    pacf_issuance_server_url: &BaseUrl,
    usecase: &str,
    selected_lang: Language,
    has_transaction_code: bool,
    data: &VecNonEmpty<IssuableDocumentTemplate>,
    help_base_url: Url,
) -> Result<Response> {
    let documents = data
        .nonempty_iter()
        .map(|doc| {
            let (credential_kind, attributes) = doc.clone().into();

            let attributes = substitute_placeholders(attributes, &mut rand::rng());

            IssuableDocument::try_new_with_random_id(credential_kind, attributes)
                .map_err(|err| web_utils::error::Error::from(anyhow::Error::from(err)))
        })
        .collect::<Result<_>>()?;

    let transaction_code = has_transaction_code.then(|| random_text_transaction_code(&mut rand::rng()));
    let transaction_code_parameters = transaction_code.clone().map(transaction_code_parameters);

    let offer_response = default_reqwest_client_builder()
        .build()
        .map_err(anyhow::Error::from)?
        .post(pacf_issuance_server_url.join("offer"))
        .json(&OfferRequest {
            documents,
            transaction_code: transaction_code_parameters,
        })
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(anyhow::Error::from)?
        .json::<OfferResponse>()
        .await
        .map_err(anyhow::Error::from)?;

    Ok(UsecaseTemplate {
        usecase,
        same_device_ul: offer_response.credential_offer_url.clone(),
        cross_device_ul: offer_response.credential_offer_url,
        transaction_code: transaction_code.as_ref().map(AsRef::as_ref),
        help_base_url,
        wallet_web_sha256: &WALLET_WEB_JS_SHA256,
        base: BaseTemplate {
            selected_lang,
            trans: &TRANSLATIONS[selected_lang],
            available_languages: &Language::iter().collect_vec(),
            language_js_sha256: &LANGUAGE_JS_SHA256,
        },
    }
    .into_response())
}

async fn attestation(
    State(state): State<Arc<ApplicationState>>,
    Path(usecase): Path<String>,
    Json(disclosed_attestations): Json<VecNonEmpty<DemoDisclosedAttestations>>,
) -> Result<Response> {
    let Some(Usecase::DisclosureBased { data, disclosed, .. }) = state.usecases.get(&usecase) else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };

    // get the requested attribute from the disclosed attributes, ignore everything else as we trust the issuance_server
    // blindly
    let requested_path = disclosed.path.iter().map(String::as_str).collect::<Vec<_>>();
    let attribute_value = disclosed_attestations
        .iter()
        .flat_map(|demo_attestations| &demo_attestations.attestations)
        .filter(|attestation| attestation.attestation_type == disclosed.credential_type)
        .exactly_one()
        .ok()
        .and_then(|document| {
            document
                .attributes
                .flattened()
                .iter()
                .find_map(|(path, attribute_value)| {
                    (path.as_ref() == requested_path).then_some(attribute_value.to_owned())
                })
        })
        .ok_or(anyhow::Error::msg("invalid disclosure result"))?;

    let Attribute::Text(attribute_text) = attribute_value else {
        // only text attributes are supported
        return Ok(StatusCode::BAD_REQUEST.into_response());
    };

    let documents: Vec<IssuableDocument> = data
        .get(attribute_text.as_str())
        .or_else(|| data.get("default"))
        .into_iter()
        .flatten()
        .cloned()
        .map(|doc| {
            let (credential_kind, attributes) = doc.into();
            IssuableDocument::try_new_with_random_id(credential_kind, attributes)
                .map_err(|err| anyhow::Error::from(err).into())
        })
        .collect::<Result<_>>()?;

    Ok(Json(documents).into_response())
}

/// Traverses all attributes (including those nested inside [`Attribute::Array`] or
/// [`Attribute::Object`]) and replaces template placeholders in text values:
/// - `{{INSERT_RANDOM_VALUE}}` with a random string of 10 digits;
/// - `{{INSERT_CURRENT_YEAR}}` with the current calendar year.
fn substitute_placeholders(attributes: Attributes, rng: &mut impl Rng) -> Attributes {
    attributes
        .into_inner()
        .into_iter()
        .map(|(key, mut attribute)| {
            substitute_placeholders_in_attribute(&mut attribute, rng);
            (key, attribute)
        })
        .collect::<IndexMap<_, _>>()
        .into()
}

fn substitute_placeholders_in_attribute(attribute: &mut Attribute, rng: &mut impl Rng) {
    match attribute {
        Attribute::Text(text) if text.as_str() == "{{INSERT_RANDOM_VALUE}}" => {
            let n: u64 = rng.next_u64() % 10_000_000_000;
            *attribute = Attribute::Text(format!("{n:010}"));
        }
        Attribute::Text(text) if text.as_str() == "{{INSERT_CURRENT_YEAR}}" => {
            *attribute = Attribute::Text(Utc::now().year().to_string());
        }
        Attribute::Array(elements) => {
            elements.iter_mut().for_each(|element| {
                substitute_placeholders_in_attribute(element, rng);
            });
        }
        Attribute::Object(map) => {
            map.values_mut().for_each(|attr| {
                substitute_placeholders_in_attribute(attr, rng);
            });
        }
        _ => {}
    }
}
