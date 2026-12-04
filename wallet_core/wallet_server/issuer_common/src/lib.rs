use openid4vc::issuer::IssuanceData;
use openid4vc::pre_authorizing_issuer::PreAuthorizingIssuer;
use server_utils::keys::PrivateKeyVariant;
use server_utils::store::SessionStoreVariant;
use status_lists::postgres::NoRevokeAll;
use status_lists::postgres::PostgresStatusListService;

use crate::nonce_store::ProofNonceStore;

mod entity;
pub mod nonce_store;
pub mod par_store;
pub mod settings;
pub mod state_bridge_store;

pub type IssuanceServerPreAuthorizingIssuer = PreAuthorizingIssuer<
    PrivateKeyVariant,
    PostgresStatusListService<PrivateKeyVariant, NoRevokeAll>,
    SessionStoreVariant<IssuanceData>,
    ProofNonceStore,
>;
