use std::sync::Arc;

use anyhow::Result;
use health_checkers::hsm::HsmChecker;
use hsm::service::Pkcs11Hsm;
use openid4vc::pre_authorizing_issuer::PreAuthorizingIssuer;
use pacf_issuance_server::server;
use pacf_issuance_server::settings::PacfIssuanceServerSettings;
use server_utils::server::wallet_server_main;

#[tokio::main]
async fn main() -> Result<()> {
    wallet_server_main("pacf_issuance_server.toml", "pacf_issuance_server", main_impl).await
}

async fn main_impl(settings: PacfIssuanceServerSettings) -> Result<()> {
    let serve_status_lists = settings.0.status_lists.serve;

    let hsm = settings
        .0
        .server_settings
        .hsm
        .clone()
        .map(Pkcs11Hsm::from_settings)
        .transpose()?;
    let hsm_checker = hsm.as_ref().map(HsmChecker::new);

    let (issuer, database_checkers, _, server_settings) = settings.0.into_issuer(hsm).await?;

    let health_checkers = health_checkers::boxed(hsm_checker)
        .into_iter()
        .chain(database_checkers.into_iter().map(|checker| Box::new(checker) as Box<_>));

    let pre_authorizing_issuer = Arc::new(PreAuthorizingIssuer::new(issuer));

    server::serve(
        pre_authorizing_issuer,
        server_settings,
        serve_status_lists,
        health_checkers,
    )
    .await
}
