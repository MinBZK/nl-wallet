use std::assert_matches;

use db_test::DbSetup;
use hsm::test::HsmSetup;
use http_utils::reqwest::default_reqwest_client_builder;
use openid4vc::issuable_document::IssuableDocument;
use openid4vc::transaction_code::TransactionCodeParameters;
use openid4vc::wallet_issuance::WalletIssuanceError;
use pacf_issuance_server::offer::OfferRequest;
use pacf_issuance_server::offer::OfferResponse;
use rstest::rstest;
use serial_test::serial;
use tempfile::TempDir;
use tests_integration::common::*;
use utils::generator::TimeGenerator;
use utils::vec_nonempty;
use wallet::IssuanceStartResult;
use wallet::Pin;
use wallet::errors::IssuanceError;

#[derive(Debug, Clone, Copy)]
enum PreAuthorizedIssuanceScenario {
    NoTransactionCode,
    TransactionCode { wrong_attempts: usize },
}

async fn start_pre_authorized_issuance(
    db_setup: &DbSetup,
    hsm_setup: &HsmSetup,
    tempdir: &TempDir,
    pin: Pin,
    transaction_code: Option<TransactionCodeParameters>,
) -> (WalletWithStorage, IssuanceStartResult) {
    let wallet = setup_wallet_env(db_setup, hsm_setup, tempdir, WalletDeviceVendor::Apple, TimeGenerator).await;
    let pacf_issuance_server = setup_pre_auth_env(db_setup).await;
    let mut wallet = do_wallet_registration(wallet, pin).await;

    // Create a pre-authorized issuance session on the issuance server, potentially with a Transaction Code.
    let documents = vec_nonempty![IssuableDocument::new_mock_museum_maandkaart()];

    let offer_response = default_reqwest_client_builder()
        .build()
        .unwrap()
        .post(pacf_issuance_server.internal.join("offer"))
        .json(&OfferRequest {
            documents,
            transaction_code,
        })
        .send()
        .await
        .unwrap()
        .json::<OfferResponse>()
        .await
        .unwrap();

    // The wallet should resolve the offer without an authorization redirect.
    let start_result = wallet
        .start_issuance_from_offer(offer_response.credential_offer_url, "nl".parse().unwrap())
        .await
        .expect("should start issuance from offer");

    (wallet, start_result)
}

#[rstest]
#[case::no_transaction_code(PreAuthorizedIssuanceScenario::NoTransactionCode)]
#[case::transaction_code(PreAuthorizedIssuanceScenario::TransactionCode { wrong_attempts: 0 })]
#[case::transaction_code_after_wrong_code(PreAuthorizedIssuanceScenario::TransactionCode { wrong_attempts: 1 })]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
#[serial(hsm)]
async fn test_pre_authorized_code_issuance(#[case] scenario: PreAuthorizedIssuanceScenario) {
    let db_setup = DbSetup::create_clean().await;
    let hsm_setup = HsmSetup::new();
    let tempdir = tempfile::tempdir().unwrap();

    let pin: Pin = "112233".into();

    let transaction_code = match scenario {
        PreAuthorizedIssuanceScenario::NoTransactionCode => None,
        PreAuthorizedIssuanceScenario::TransactionCode { .. } => Some(TransactionCodeParameters::new_mock()),
    };

    let (mut wallet, start_result) =
        start_pre_authorized_issuance(&db_setup, &hsm_setup, &tempdir, pin.clone(), transaction_code.clone()).await;

    match (scenario, transaction_code) {
        (PreAuthorizedIssuanceScenario::NoTransactionCode, None) => {
            assert_matches!(start_result, IssuanceStartResult::Authorized { .. });
        }
        (PreAuthorizedIssuanceScenario::TransactionCode { wrong_attempts }, Some(transaction_code)) => {
            assert_matches!(start_result, IssuanceStartResult::TransactionCode { .. });

            // If the Pre-Authorized session requires a Transaction Code, we need to perform that step before the
            // credentials can actually be issued. If the test scenario calls for it, submit `wrong_attempts` wrong
            // code(s) first.
            for _ in 0..wrong_attempts {
                let error = wallet
                    .continue_issuance_with_transaction_code("54321".to_string())
                    .await
                    .expect_err("submitting a wrong Transaction Code should fail");

                assert_matches!(
                    error,
                    IssuanceError::IssuanceSession(WalletIssuanceError::InvalidTransactionCode)
                );
            }

            wallet
                .continue_issuance_with_transaction_code(transaction_code.code.as_ref().to_string())
                .await
                .expect("submitting the correct Transaction Code should succeed");
        }
        _ => unreachable!(),
    }

    // Issue the attestations with the wallet PIN, then commit them after review.
    let reviewed_attestations = wallet
        .issue_credentials_for_review(pin)
        .await
        .expect("should issue credentials for review");

    assert_eq!(reviewed_attestations.len().get(), 1);

    wallet
        .commit_issued_credentials()
        .await
        .expect("should commit issued credentials");

    // Check that every reviewed attestation is present in the wallet database after issuance.
    let attestations = wallet_attestations(&mut wallet).await;

    for reviewed in &reviewed_attestations {
        assert!(
            attestations
                .iter()
                .any(|a| a.attestation_type == reviewed.attestation_type && a.attributes == reviewed.attributes),
            "attestation for '{}' not found in wallet",
            reviewed.attestation_type,
        );
    }

    assert_eq!(
        attestations.first().unwrap().attestation_type,
        "com.example.museum_maandkaart".to_string()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
#[serial(hsm)]
async fn test_pre_authorized_code_issuance_transaction_code_max_attempts() {
    let db_setup = DbSetup::create_clean().await;
    let hsm_setup = HsmSetup::new();
    let tempdir = tempfile::tempdir().unwrap();

    let (mut wallet, start_result) = start_pre_authorized_issuance(
        &db_setup,
        &hsm_setup,
        &tempdir,
        "112233".into(),
        Some(TransactionCodeParameters::new_mock()),
    )
    .await;

    assert_matches!(start_result, IssuanceStartResult::TransactionCode { .. });

    // Send two wrong Transaction Code attempts to the Issuer, both of which should result in
    // `WalletIssuanceError::InvalidTransactionCode`, indicating to the UI that the user can retry entering the code.
    for _ in 0..2 {
        let error = wallet
            .continue_issuance_with_transaction_code("54321".to_string())
            .await
            .expect_err("submitting a wrong Transaction Code should fail");

        assert_matches!(
            error,
            IssuanceError::IssuanceSession(WalletIssuanceError::InvalidTransactionCode)
        );
    }

    // The third attempt with a wrong Transaction Code should cause the Issuer to invalidate the session, resulting in a
    // `WalletIssuanceError::PreAuthorizedCodeInvalid`. The user can no longer retry entering the code.
    let error = wallet
        .continue_issuance_with_transaction_code("54321".to_string())
        .await
        .expect_err("submitting a wrong Transaction Code too many times should fail");

    assert_matches!(
        error,
        IssuanceError::IssuanceSession(WalletIssuanceError::PreAuthorizedCodeInvalid)
    );
}
