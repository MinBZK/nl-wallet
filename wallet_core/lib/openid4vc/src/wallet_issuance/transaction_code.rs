use wscd::wia::WiaClient;

use super::TransactionCodeHints;
use super::TransactionCodeSession;
use super::WalletIssuanceError;
use super::issuance_session::HttpIssuanceSession;

#[derive(Debug)]
pub struct HttpTransactionCodeSession {}

impl TransactionCodeSession for HttpTransactionCodeSession {
    type Issuance = HttpIssuanceSession;

    fn transaction_code_hints(&self) -> &TransactionCodeHints {
        // TODO (PVW-6576): Implement providing Transaction Code hints taken from Credential Offer.
        todo!();
    }

    async fn submit_transaction_code(
        &self,
        _transaction_code: String,
        _wia_client: &impl WiaClient,
    ) -> Result<Self::Issuance, WalletIssuanceError> {
        // TODO (PVW-6576): Implement sending Token Request with `tx_code`.
        todo!();
    }
}
