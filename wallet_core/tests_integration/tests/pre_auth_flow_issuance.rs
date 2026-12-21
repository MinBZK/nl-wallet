use db_test::DbSetup;
use hsm::test::HsmSetup;
use http_utils::reqwest::default_reqwest_client_builder;
use openid4vc::issuable_document::IssuableDocument;
use pacf_issuance_server::offer::OfferRequest;
use pacf_issuance_server::offer::OfferResponse;
use serial_test::serial;
use tests_integration::common::*;
use utils::generator::TimeGenerator;
use utils::vec_nonempty;
use wallet::IssuanceStartResult;
use wallet::Pin;

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
#[serial(hsm)]
async fn test_pre_authorized_code_issuance() {
    let db_setup = DbSetup::create_clean().await;
    let hsm_setup = HsmSetup::new();
    let tempdir = tempfile::tempdir().unwrap();

    let pin: Pin = "112233".into();

    let wallet = setup_wallet_env(
        &db_setup,
        &hsm_setup,
        &tempdir,
        WalletDeviceVendor::Apple,
        TimeGenerator,
    )
    .await;
    let pacf_issuance_server = setup_pre_auth_env(&db_setup).await;
    let mut wallet = do_wallet_registration(wallet, pin.clone()).await;

    // Create a pre-authorized issuance session on the issuance server.
    let documents = vec_nonempty![IssuableDocument::new_mock_museum_maandkaart()];

    let offer_response = default_reqwest_client_builder()
        .build()
        .unwrap()
        .post(pacf_issuance_server.internal.join("offer"))
        .json(&OfferRequest {
            documents,
            transaction_code: None,
        })
        .send()
        .await
        .unwrap()
        .json::<OfferResponse>()
        .await
        .unwrap();

    // The wallet should resolve the offer without an authorization redirect.
    let IssuanceStartResult::Authorized { .. } = wallet
        .start_issuance_from_offer(offer_response.credential_offer_url, "nl".parse().unwrap())
        .await
        .expect("should start issuance from offer")
    else {
        panic!("expected no previews");
    };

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
