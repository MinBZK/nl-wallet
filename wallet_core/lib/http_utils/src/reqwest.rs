use std::hash::Hash;
use std::hash::Hasher;
use std::time::Duration;

use derive_more::AsRef;
use derive_more::Debug;
use http::HeaderMap;
use http::HeaderValue;
use http::Method;
use http::header;
use http::header::ACCEPT;
use mime::APPLICATION_JSON;
use mime::Mime;
use reqwest::Certificate;
use reqwest::Client;
use reqwest::ClientBuilder;
use reqwest::IntoUrl;
use reqwest::RequestBuilder;
use reqwest::Response;
use reqwest::tls::Version;
use serde::de::DeserializeOwned;
use x509_parser::error::X509Error;
use x509_parser::prelude::FromDer;
use x509_parser::prelude::X509Certificate;

use crate::urls::BaseUrl;

const CLIENT_REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const CLIENT_CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

pub const APPLICATION_JWT: &str = "application/jwt";

/// Wrapper around a [`Certificate`] implementing `PartialEq`, `Eq` and `Hash`. In addition, it implements
/// the necessary `From`/`TryFrom` implementations so that it can be (de)serialised using `serde_with`.
#[derive(Clone, Debug, AsRef)]
pub struct ReqwestTrustAnchor {
    #[debug(skip)]
    #[as_ref([u8])]
    der_bytes: Vec<u8>,
    certificate: Certificate,
}

impl ReqwestTrustAnchor {
    pub fn as_certificate(&self) -> &Certificate {
        &self.certificate
    }

    pub fn into_certificate(self) -> Certificate {
        self.certificate
    }
}

impl PartialEq for ReqwestTrustAnchor {
    fn eq(&self, other: &Self) -> bool {
        self.der_bytes == other.der_bytes
    }
}

impl Eq for ReqwestTrustAnchor {}

impl Hash for ReqwestTrustAnchor {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.der_bytes.hash(state);
    }
}

impl TryFrom<Vec<u8>> for ReqwestTrustAnchor {
    type Error = x509_parser::nom::Err<X509Error>;

    fn try_from(value: Vec<u8>) -> Result<Self, Self::Error> {
        // Certificate::from_der does not parse the bytes when using `rustls`, so we explicitly parse it here to ensure
        // the bytes represent a valid X.509 certificate.
        let _ = X509Certificate::from_der(&value)?;
        // We know this will succeed, because the `rustls` feature is enabled, and because we have just verified it.
        let certificate = Certificate::from_der(&value).unwrap();
        Ok(Self {
            der_bytes: value,
            certificate,
        })
    }
}

pub trait IntoReqwestClient {
    fn try_into_custom_client<F>(self, builder_adapter: F) -> Result<ReqwestClient, reqwest::Error>
    where
        F: FnOnce(ClientBuilder) -> ClientBuilder;

    fn try_into_custom_json_client<F>(self, builder_adapter: F) -> Result<ReqwestClient, reqwest::Error>
    where
        F: FnOnce(ClientBuilder) -> ClientBuilder,
        Self: Sized,
    {
        self.try_into_custom_client(|builder| builder_adapter(client_builder_accept_json(builder)))
    }

    fn try_into_client(self) -> Result<ReqwestClient, reqwest::Error>
    where
        Self: Sized,
    {
        self.try_into_custom_client(std::convert::identity)
    }

    fn try_into_json_client(self) -> Result<ReqwestClient, reqwest::Error>
    where
        Self: Sized,
    {
        self.try_into_custom_json_client(std::convert::identity)
    }
}

#[derive(Debug, Clone)]
pub enum ReqwestClientUrl<'a> {
    Base,
    Relative(&'a str),
}

#[derive(Debug, Clone)]
pub struct ReqwestClient {
    client: Client,
    pub base_url: BaseUrl,
}

impl ReqwestClient {
    pub(crate) fn new(client: Client, base_url: BaseUrl) -> Self {
        Self { client, base_url }
    }

    async fn send_custom_request<F>(
        &self,
        method: Method,
        url: ReqwestClientUrl<'_>,
        request_adapter: F,
    ) -> Result<Response, reqwest::Error>
    where
        F: FnOnce(RequestBuilder) -> RequestBuilder,
    {
        let url = match url {
            ReqwestClientUrl::Base => self.base_url.as_ref().clone(),
            ReqwestClientUrl::Relative(path) => self.base_url.clone().join(path),
        };

        let request = request_adapter(self.client.request(method, url)).build()?;
        let response = self.client.execute(request).await?;

        Ok(response)
    }

    async fn send_request(&self, method: Method, url: ReqwestClientUrl<'_>) -> Result<Response, reqwest::Error> {
        self.send_custom_request(method, url, std::convert::identity).await
    }

    pub async fn send_custom_get<F>(
        &self,
        url: ReqwestClientUrl<'_>,
        request_adapter: F,
    ) -> Result<Response, reqwest::Error>
    where
        F: FnOnce(RequestBuilder) -> RequestBuilder,
    {
        self.send_custom_request(Method::GET, url, request_adapter).await
    }

    pub async fn send_get(&self, url: ReqwestClientUrl<'_>) -> Result<Response, reqwest::Error> {
        self.send_request(Method::GET, url).await
    }

    pub async fn send_custom_post<F>(
        &self,
        url: ReqwestClientUrl<'_>,
        request_adapter: F,
    ) -> Result<Response, reqwest::Error>
    where
        F: FnOnce(RequestBuilder) -> RequestBuilder,
    {
        self.send_custom_request(Method::POST, url, request_adapter).await
    }

    pub async fn send_post(&self, url: ReqwestClientUrl<'_>) -> Result<Response, reqwest::Error> {
        self.send_request(Method::POST, url).await
    }
}

pub fn parse_content_type(response: &Response) -> Option<Mime> {
    response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|content_type| content_type.to_str().ok())
        .and_then(|content_type| content_type.parse().ok())
}

/// Create a [`ClientBuilder`] with sensible defaults that should be applied project-wide.
pub fn default_reqwest_client_builder() -> ClientBuilder {
    // Enable gzip compression by default, but explicitly disable any other compression algorithm,
    // to prevent these from being automatically enabled by `reqwest` feature flags.
    Client::builder()
        .timeout(CLIENT_REQUEST_TIMEOUT)
        .connect_timeout(CLIENT_CONNECT_TIMEOUT)
        .gzip(true)
        .no_brotli()
        .no_zstd()
        .no_deflate()
        .tls_built_in_root_certs(true)
        .min_tls_version(Version::TLS_1_2)
        // Force `rustls`, which only supports strong ciphers <https://docs.rs/rustls/latest/rustls/crypto/ring/cipher_suite/index.html>
        .use_rustls_tls()
        .user_agent("eudi-wallet")
}

/// Create a [`ClientBuilder`] with sensible defaults that is TLS-only.
pub fn default_tls_reqwest_client_builder() -> ClientBuilder {
    default_reqwest_client_builder().https_only(true)
}

/// Create a [`ClientBuilder`] that is TLS-only and validates certificates signed with the supplied trust anchors (root
/// certificates) as well as the built-in root certificates.
pub fn tls_reqwest_client_builder(trust_anchors: impl IntoIterator<Item = Certificate>) -> ClientBuilder {
    trust_anchors
        .into_iter()
        .fold(default_tls_reqwest_client_builder(), |builder, root_ca| {
            builder.add_root_certificate(root_ca)
        })
}

/// Create a [`ClientBuilder`] that only validates certificates signed with the supplied trust anchors (root
/// certificates). The built-in root certificates are therefore disabled and the client will only work over https.
pub fn tls_pinned_client_builder(trust_anchors: impl IntoIterator<Item = Certificate>) -> ClientBuilder {
    tls_reqwest_client_builder(trust_anchors).tls_built_in_root_certs(false)
}

fn client_builder_accept_json(builder: ClientBuilder) -> ClientBuilder {
    builder.default_headers(HeaderMap::from_iter([(
        header::ACCEPT,
        HeaderValue::from_static(APPLICATION_JSON.as_ref()),
    )]))
}

#[derive(Debug, Clone)]
pub struct HttpClient(Client);

impl HttpClient {
    pub fn new(client: Client) -> Self {
        Self(client)
    }

    pub fn try_new(client_builder: ClientBuilder) -> Result<Self, reqwest::Error> {
        let client = client_builder.build()?;

        Ok(Self(client))
    }

    pub async fn get_json<T>(&self, url: impl IntoUrl) -> Result<T, reqwest::Error>
    where
        T: DeserializeOwned,
    {
        self.get_json_with(url, std::convert::identity).await
    }

    pub async fn get_json_with<T, F>(&self, url: impl IntoUrl, adapter: F) -> Result<T, reqwest::Error>
    where
        T: DeserializeOwned,
        F: FnOnce(RequestBuilder) -> RequestBuilder,
    {
        let request_builder = self.0.get(url).header(ACCEPT, APPLICATION_JSON.as_ref());

        adapter(request_builder).send().await?.error_for_status()?.json().await
    }

    pub async fn get_jwt(&self, url: impl IntoUrl) -> Result<String, reqwest::Error> {
        self.0
            .get(url)
            .header(ACCEPT, APPLICATION_JWT)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await
    }

    pub fn request(&self, method: Method, url: impl IntoUrl) -> RequestBuilder {
        self.0.request(method, url)
    }

    pub async fn post<F>(&self, url: impl IntoUrl, adapter: F) -> Result<Response, reqwest::Error>
    where
        F: FnOnce(RequestBuilder) -> RequestBuilder,
    {
        adapter(self.0.post(url)).send().await
    }

    pub async fn delete<F>(&self, url: impl IntoUrl, adapter: F) -> Result<Response, reqwest::Error>
    where
        F: FnOnce(RequestBuilder) -> RequestBuilder,
    {
        adapter(self.0.delete(url)).send().await
    }
}

/// Read `response` bytes in chunks with a `max_response_size`, to avoid exhausting memory.
/// Returns None when the read size exceeds `max_response_size`.
pub async fn bytes_with_max_response_size(
    response: &mut Response,
    max_response_size: usize,
) -> Result<Option<Vec<u8>>, reqwest::Error> {
    // Read the body in chunks rather than via `.bytes()`, so a CRL distribution point cannot
    // exhaust memory by returning an unbounded or never-ending response body.
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() + chunk.len() > max_response_size {
            return Ok(None);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(Some(bytes))
}

#[cfg(any(test, feature = "test"))]
pub mod test {
    use base64::Engine;
    use base64::prelude::BASE64_STANDARD;
    use utils::vec_nonempty;

    use super::ReqwestTrustAnchor;
    use crate::client::TlsPinningConfig;

    pub const TEST_CERTIFICATE_BASE64: &str = "MIIBUzCB+6ADAgECAhRGv/y0WtvIgkZodTBjwPMTvUcrujAKBggqhkjOPQQDAjAPMQ0wCwYDVQQDDAR0ZXN0MB4XDTI2MDMxMDE2MTUyM1oXDTI3MDMxMTE2MTUyM1owDzENMAsGA1UEAwwEdGVzdDBZMBMGByqGSM49AgEGCCqGSM49AwEHA0IABIIT6QWW/A3sM0BDxZje7PvqheHP4qA1tEC2fSPBj+RbzOyUl6e39tB8nHZDFpk/UrRoLRYpJfa2PCebGeO+dBmjNTAzMB0GA1UdDgQWBBS/TIByJWDzfwSizPd6VRU/BQE4zTASBgNVHRMBAf8ECDAGAQH/AgEAMAoGCCqGSM49BAMCA0cAMEQCIGahEuSBxSDpgLIdGpSbVfqMKdLQ9c9ErbueoxFZZChbAiAGMCrYxBD4YRrhoiSdIndASo8RI9577oaKprb0KFa+Eg==";

    pub fn get_test_trust_anchor() -> ReqwestTrustAnchor {
        ReqwestTrustAnchor::try_from(BASE64_STANDARD.decode(TEST_CERTIFICATE_BASE64).unwrap()).unwrap()
    }

    pub fn get_tls_pinning_config_for_url(url: &str) -> TlsPinningConfig {
        TlsPinningConfig::try_new(url.parse().unwrap(), vec_nonempty![get_test_trust_anchor()]).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use base64::prelude::BASE64_STANDARD;
    use base64::prelude::Engine;
    use rstest::rstest;

    use super::ReqwestTrustAnchor;
    use crate::reqwest::test::TEST_CERTIFICATE_BASE64;

    #[test]
    fn request_trust_anchor_from_bytes_success() {
        let der_bytes = BASE64_STANDARD.decode(TEST_CERTIFICATE_BASE64).expect("valid base64");

        let trust_anchor_result: Result<ReqwestTrustAnchor, _> = der_bytes.try_into();
        let _ = trust_anchor_result.unwrap();
    }

    #[rstest]
    #[case("")]
    #[case("SGVsbG8gV29ybGQh")]
    fn reqwest_trust_anchor_from_bytes_errors(#[case] input: &str) {
        let der_bytes = BASE64_STANDARD.decode(input).expect("valid base64");

        let _ = ReqwestTrustAnchor::try_from(der_bytes).expect_err("should fail");
    }
}
