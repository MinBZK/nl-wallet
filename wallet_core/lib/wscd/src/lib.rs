pub mod issuance;
#[cfg(feature = "test")]
pub mod mock_remote;
pub mod payload;
pub mod wia;

#[cfg(feature = "test")]
pub mod mock {
    pub const MOCK_WALLET_CLIENT_ID: &str = "mock_wallet_client_id";
}
