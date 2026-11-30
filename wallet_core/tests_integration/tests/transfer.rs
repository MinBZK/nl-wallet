use std::assert_matches;

use attestation_types::credential_format::Format;
use db_test::DbSetup;
use hsm::test::HsmSetup;
use openid4vc::disclosure_session::DisclosureUriSource;
use serial_test::serial;
use tempfile::TempDir;
use tests_integration::common::WalletWithStorage;
use tests_integration::common::do_pid_issuance;
use tests_integration::common::do_wallet_registration;
use tests_integration::common::setup_env_default;
use tests_integration::common::setup_file_wallet;
use tests_integration::common::universal_link;
use tests_integration::common::wallet_attestations;
use wallet::Pin;
use wallet::TransferSessionState;
use wallet::errors::ChangePinError;
use wallet::errors::InstructionError;

struct WalletData {
    pub wallet: WalletWithStorage,
    pub pin: Pin,
    pub tempdir: TempDir,
}

async fn assert_states(
    expected_state: TransferSessionState,
    destination: &mut WalletWithStorage,
    source: &mut WalletWithStorage,
) {
    assert_state(expected_state, source).await;
    assert_state(expected_state, destination).await;
}

async fn assert_state(expected_state: TransferSessionState, wallet: &mut WalletWithStorage) {
    assert_eq!(wallet.get_transfer_status().await.unwrap(), expected_state);
}

async fn init_wallets(db_setup: &DbSetup, hsm_setup: &HsmSetup) -> (WalletData, WalletData) {
    let source_wallet_pin: Pin = "112233".into();
    let destination_wallet_pin: Pin = "332211".into();

    let source_tempdir = TempDir::new().unwrap();
    let destination_tempdir = TempDir::new().unwrap();

    let (config_server_config, mock_device_config, wallet_config, issuance_data, _) =
        setup_env_default(db_setup, hsm_setup).await;

    let mut source = setup_file_wallet(
        config_server_config.clone(),
        wallet_config.clone(),
        mock_device_config.google_key_holder(),
        source_tempdir.path().to_path_buf(),
    )
    .await;
    source = do_wallet_registration(source, source_wallet_pin.clone()).await;
    source = do_pid_issuance(source, source_wallet_pin.clone()).await;
    source
        .start_disclosure(
            &universal_link(
                issuance_data.issuance_server.public.as_base_url(),
                &issuance_data.degree_client_ids,
                Format::SdJwt,
            ),
            DisclosureUriSource::Link,
        )
        .await
        .unwrap();
    source
        .continue_disclosure_based_issuance(&[0], source_wallet_pin.clone(), "nl".parse().unwrap())
        .await
        .unwrap();
    source.accept_issuance(source_wallet_pin.clone()).await.unwrap();

    let mut destination = setup_file_wallet(
        config_server_config,
        wallet_config,
        mock_device_config.apple_key_holder(),
        destination_tempdir.path().to_path_buf(),
    )
    .await;
    destination = do_wallet_registration(destination, destination_wallet_pin.clone()).await;
    destination = do_pid_issuance(destination, destination_wallet_pin.clone()).await;

    (
        WalletData {
            wallet: source,
            pin: source_wallet_pin,
            tempdir: source_tempdir,
        },
        WalletData {
            wallet: destination,
            pin: destination_wallet_pin,
            tempdir: destination_tempdir,
        },
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
#[serial(hsm)]
async fn ltc62_test_wallet_transfer() {
    let db_setup = DbSetup::create_clean().await;
    let hsm_setup = HsmSetup::new();
    let (
        WalletData {
            wallet: mut source,
            pin: source_wallet_pin,
            tempdir: _source_tempdir,
        },
        WalletData {
            wallet: mut destination,
            pin: destination_wallet_pin,
            tempdir: _destination_tempdir,
        },
    ) = init_wallets(&db_setup, &hsm_setup).await;

    let url = destination.init_transfer().await.unwrap();

    assert_state(TransferSessionState::Created, &mut destination).await;

    source.pair_transfer(url).await.unwrap();

    assert_states(TransferSessionState::Paired, &mut destination, &mut source).await;

    // Other instructions are not allowed during transfer
    let err = destination
        .begin_change_pin(destination_wallet_pin.clone(), "565656".into())
        .await
        .expect_err("should fail during transfer");
    assert_matches!(
        err,
        ChangePinError::Instruction(InstructionError::InstructionValidation)
    );
    let err = source
        .begin_change_pin(source_wallet_pin.clone(), "565656".into())
        .await
        .expect_err("should fail during transfer");
    assert_matches!(
        err,
        ChangePinError::Instruction(InstructionError::InstructionValidation)
    );

    source.confirm_transfer(source_wallet_pin.clone()).await.unwrap();

    assert_states(TransferSessionState::Confirmed, &mut destination, &mut source).await;

    source.send_wallet_payload().await.unwrap();

    assert_states(TransferSessionState::Uploaded, &mut destination, &mut source).await;

    destination.receive_wallet_payload().await.unwrap();

    assert_state(TransferSessionState::Success, &mut source).await;

    // Check if the content of the destination wallet
    let attestations = wallet_attestations(&mut destination).await;
    assert_eq!(4, attestations.len());

    // Check that the source wallet is empty
    let attestations = wallet_attestations(&mut source).await;
    assert!(attestations.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
#[serial(hsm)]
async fn ltc63_test_wallet_transfer_canceled_from_source() {
    let db_setup = DbSetup::create_clean().await;
    let hsm_setup = HsmSetup::new();
    let (mut source_data, mut destination_data) = init_wallets(&db_setup, &hsm_setup).await;

    let url = destination_data.wallet.init_transfer().await.unwrap();

    assert_state(TransferSessionState::Created, &mut destination_data.wallet).await;

    source_data.wallet.pair_transfer(url).await.unwrap();

    assert_states(
        TransferSessionState::Paired,
        &mut destination_data.wallet,
        &mut source_data.wallet,
    )
    .await;

    source_data.wallet.cancel_transfer(false).await.unwrap();

    assert_state(TransferSessionState::Canceled, &mut destination_data.wallet).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
#[serial(hsm)]
async fn ltc64_test_wallet_transfer_canceled_from_destination() {
    let db_setup = DbSetup::create_clean().await;
    let hsm_setup = HsmSetup::new();
    let (
        WalletData {
            wallet: mut source,
            pin: source_wallet_pin,
            tempdir: _source_tempdir,
        },
        WalletData {
            wallet: mut destination,
            tempdir: _destination_tempdir,
            ..
        },
    ) = init_wallets(&db_setup, &hsm_setup).await;

    let url = destination.init_transfer().await.unwrap();

    assert_state(TransferSessionState::Created, &mut destination).await;

    source.pair_transfer(url).await.unwrap();

    assert_states(TransferSessionState::Paired, &mut destination, &mut source).await;

    source.confirm_transfer(source_wallet_pin.clone()).await.unwrap();

    assert_states(TransferSessionState::Confirmed, &mut destination, &mut source).await;

    source.send_wallet_payload().await.unwrap();

    assert_state(TransferSessionState::Uploaded, &mut source).await;

    destination.cancel_transfer(false).await.unwrap();

    assert_state(TransferSessionState::Canceled, &mut source).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
#[serial(hsm)]
async fn ltc63_test_retry_transfer_after_canceled() {
    let db_setup = DbSetup::create_clean().await;
    let hsm_setup = HsmSetup::new();
    let (mut source_data, mut destination_data) = init_wallets(&db_setup, &hsm_setup).await;

    let url = destination_data.wallet.init_transfer().await.unwrap();

    assert_state(TransferSessionState::Created, &mut destination_data.wallet).await;

    source_data.wallet.pair_transfer(url).await.unwrap();

    assert_states(
        TransferSessionState::Paired,
        &mut destination_data.wallet,
        &mut source_data.wallet,
    )
    .await;

    source_data.wallet.cancel_transfer(false).await.unwrap();

    assert_state(TransferSessionState::Canceled, &mut destination_data.wallet).await;

    let _url = destination_data.wallet.init_transfer().await.unwrap();

    assert_state(TransferSessionState::Created, &mut destination_data.wallet).await;
}
