use std::assert_matches;
use std::collections::HashSet;
use std::num::NonZeroUsize;
use std::time::Duration;
use std::vec;

use attestation_types::status_claim::StatusClaim;
use audit_log::model::mock::MockAuditLog;
use chrono::Utc;
use crypto::kid::Kid;
use crypto::server_keys::generate::Ca;
use crypto::trust_anchor::TrustAnchors;
use crypto::utils::random_bytes;
use crypto::utils::random_string;
use db_test::DbName;
use db_test::DbSetup;
use futures::future::join_all;
use futures::future::try_join_all;
use hsm::model::test::MockHsm;
use hsm::service::HsmError;
use itertools::Either;
use itertools::Itertools;
use p256::ecdsa::SigningKey;
use p256::elliptic_curve::Generate;
use rstest::rstest;
use status_lists::ExternalId;
use status_lists::config::StatusListConfig;
use status_lists::postgres::PostgresStatusListService;
use status_lists::postgres::revocation_helper::PostgresRevocationHelper;
use status_lists::publish::PublishDir;
use token_status_list::status_list::StatusType;
use token_status_list::status_list_jwt::StatusListJwt;
use token_status_list::status_list_service::StatusListService;
use utils::generator::mock::MockTimeGenerator;
use utils::num::NonZeroU31;
use utils::num::U31;
use utils::vec_at_least::VecNonEmptyUnique;
use utils::vec_nonempty;
use uuid::Uuid;
use wallet_account::RevocationCode;
use wallet_account::messages::errors::RevocationReason;
use wallet_provider_domain::keys::KidPair;
use wallet_provider_domain::model::wallet_user::RecoveryCode;
use wallet_provider_domain::model::wallet_user::WalletId;
use wallet_provider_domain::model::wallet_user::WalletUserAttestationCreate;
use wallet_provider_domain::model::wallet_user::WalletUserCreate;
use wallet_provider_domain::model::wallet_user::WalletUserState;
use wallet_provider_domain::model::wallet_user::WithKid;
use wallet_provider_domain::repository::Committable;
use wallet_provider_domain::repository::TransactionStarter;
use wallet_provider_domain::repository::WalletUserRepository;
use wallet_provider_persistence::database::Db;
use wallet_provider_persistence::repositories::Repositories;
use wallet_provider_persistence::test::WalletDeviceVendor;
use wallet_provider_persistence::test::clear_flags_dropper;
use wallet_provider_persistence::test::create_wallet_user_with_random_keys;
use wallet_provider_persistence::test::db_from_setup;
use wallet_provider_persistence::test::encrypted_pin_key;
use wallet_provider_persistence::wallet_user;
use wallet_provider_persistence::wallet_user_wia;
use wallet_provider_service::account_server::UserState;
use wallet_provider_service::account_server::mock::user_state;
use wallet_provider_service::flags::WalletFlags;
use wallet_provider_service::flags::mock::StubWalletFlags;
use wallet_provider_service::keys::revocation_code_key_identifiers;
use wallet_provider_service::revocation::RevocationError;
use wallet_provider_service::revocation::encrypt_revocation_code;
use wallet_provider_service::revocation::revoke_solution;
use wallet_provider_service::revocation::revoke_wallet_by_revocation_code;
use wallet_provider_service::revocation::revoke_wallets_by_recovery_code;
use wallet_provider_service::revocation::revoke_wallets_by_wallet_id;
use wallet_provider_service::revocation::system_revoke_wallets_by_recovery_code_list;
use wallet_provider_service::wallet_certificate::mock::REVOCATION_CODE_ENCRYPTION_KID;
use wallet_provider_service::wallet_certificate::mock::generate_revocation_code_keys;
use wallet_provider_service::wallet_certificate::mock::setup_hsm;

async fn setup_state(
    db_setup: &DbSetup,
    publish_dir: PublishDir,
) -> (
    UserState<
        Repositories,
        StubWalletFlags,
        MockHsm<HsmError>,
        SigningKey,
        PostgresStatusListService<SigningKey, StubWalletFlags>,
    >,
    PostgresRevocationHelper,
) {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db: Db = db_from_setup(db_setup).await;

    let key_pair = ca.generate_issuer_status_list_mock().unwrap();

    let config = StatusListConfig {
        list_size: NonZeroU31::try_new(100).unwrap(),
        create_threshold: U31::ZERO, // no new lists are needed during test
        expiry: Duration::from_secs(3600),
        refresh_threshold: Duration::from_secs(600),
        ttl: None,
        base_url: "https://example.com/".parse().unwrap(),
        context_path: "tsl".to_string(),
        publish_dir,
        key_pair,
    };

    let db_connection = db.to_connection();
    let flags = StubWalletFlags::default();
    let service = PostgresStatusListService::try_new(&random_string(20), db_connection.clone(), config, flags.clone())
        .await
        .unwrap();
    try_join_all(service.initialize_lists().await.unwrap()).await.unwrap();

    let hsm = setup_hsm().await;

    let state = user_state(
        Repositories::from(db),
        flags,
        hsm,
        Kid::try_from("0").unwrap(),
        TrustAnchors::empty(),
        service,
    );
    let helper = PostgresRevocationHelper::new(db_connection);

    (state, helper)
}

async fn register_wallets_with_wias(
    wias_per_wallet: Vec<usize>,
    user_state: &UserState<
        Repositories,
        StubWalletFlags,
        MockHsm<HsmError>,
        SigningKey,
        PostgresStatusListService<SigningKey, StubWalletFlags>,
    >,
) -> (Vec<WalletId>, Vec<Vec<(Uuid, StatusClaim)>>) {
    let (wallets, wias): (Vec<WalletId>, Vec<Vec<(Uuid, StatusClaim)>>) =
        join_all(wias_per_wallet.into_iter().map(async |wia_count| {
            let tx = user_state.repositories.begin_transaction().await.unwrap();
            let wallet_id: WalletId = random_string(32).into();

            // manually create a user and some WIA IDs, bypassing registration logic
            let user_uuid =
                create_wallet_user_with_random_keys(&tx, WalletDeviceVendor::Apple, wallet_id.clone()).await;

            let mut wias: Vec<(Uuid, StatusClaim)> = vec![];
            for _ in 0..wia_count {
                let wia_id = Uuid::new_v4();
                let claim = user_state
                    .wia_status_list
                    .obtain_status_claims(wia_id, None, NonZeroUsize::MIN)
                    .await
                    .unwrap()
                    .into_iter()
                    .exactly_one() // only one claim per WIA ID
                    .unwrap();
                wallet_user_wia::create(&tx, user_uuid, wia_id).await.unwrap();

                wias.push((wia_id, claim));
            }

            tx.commit().await.unwrap();
            (wallet_id, wias)
        }))
        .await
        .into_iter()
        .unzip();

    (wallets, wias)
}

async fn status_type_for_claim(claim: &StatusClaim, publish_dir: &PublishDir) -> StatusType {
    let StatusClaim::StatusList(claim) = claim;

    let external_id = claim.uri.path().split('/').next_back().unwrap();
    let external_id = ExternalId::try_from(external_id).unwrap();
    let path = publish_dir.jwt_path(&external_id);
    tokio::fs::read_to_string(path)
        .await
        .unwrap()
        .parse::<StatusListJwt>()
        .unwrap()
        .dangerous_parse_unverified()
        .unwrap()
        .1
        .status_list
        .unpack()
        .get(
            claim
                .idx
                .try_into()
                .expect("should always work on 32- or higher bit systems"),
        )
}

#[expect(clippy::too_many_arguments, reason = "Test function")]
async fn verify_revocation(
    wallet_ids: impl IntoIterator<Item = &WalletId>,
    expected_revocation_reason: Option<RevocationReason>,
    wia_id_and_claim: impl IntoIterator<Item = &(Uuid, StatusClaim)>,
    publish_dir: Option<&PublishDir>,
    user_state: &UserState<
        Repositories,
        StubWalletFlags,
        MockHsm<HsmError>,
        SigningKey,
        PostgresStatusListService<SigningKey, StubWalletFlags>,
    >,
    revocation_helper: &PostgresRevocationHelper,
    expected_status_type: StatusType,
) {
    // verify wallet revocation
    join_all(wallet_ids.into_iter().map(async |wallet_id| {
        let tx = user_state.repositories.begin_transaction().await.unwrap();
        let wallet_user = wallet_user::find_wallet_user_by_wallet_id(&tx, wallet_id)
            .await
            .unwrap()
            .unwrap_found();
        assert_eq!(
            wallet_user.state == WalletUserState::Revoked,
            expected_revocation_reason.is_some()
        );
        assert_eq!(
            wallet_user.revocation_registration.is_some(),
            expected_revocation_reason.is_some()
        );
        assert_eq!(
            wallet_user.revocation_registration.map(|r| r.reason),
            expected_revocation_reason
        );
        tx.commit().await.unwrap();
    }))
    .await;

    // verify wia revocation
    join_all(wia_id_and_claim.into_iter().map(async |(wia_id, wia_claim)| {
        let batch = revocation_helper.get_attestation_batch(*wia_id).await.unwrap();
        assert_eq!(expected_status_type == StatusType::Invalid, batch.is_revoked);

        // only verify status list content if publish dir is provided
        if let Some(publish_dir) = publish_dir {
            // since the status list is not served in this test, we read it directly from disk
            let status_type = status_type_for_claim(wia_claim, publish_dir).await;
            assert_eq!(status_type, expected_status_type);
        }
    }))
    .await;
}

fn partition_by_indices<T>(iterator: impl IntoIterator<Item = T>, indices_to_revoke: &[usize]) -> (Vec<T>, Vec<T>) {
    iterator.into_iter().enumerate().partition_map(|(i, val)| {
        if indices_to_revoke.contains(&i) {
            Either::Left(val)
        } else {
            Either::Right(val)
        }
    })
}

fn revocation_code_kids() -> KidPair {
    KidPair {
        current: REVOCATION_CODE_ENCRYPTION_KID.clone(),
        previous: None,
    }
}

/// The revocation code kids as they are after a key rollover: a newly generated key is the current one, and
/// the key that was current before is the previous one.
async fn rolled_over_revocation_code_kids(hsm: &MockHsm<HsmError>) -> KidPair {
    let new_kid = Kid::try_new("rolled_over_revocation_code_key").unwrap();
    generate_revocation_code_keys(hsm, &new_kid).await;

    KidPair {
        current: new_kid,
        previous: Some(REVOCATION_CODE_ENCRYPTION_KID.clone()),
    }
}

#[expect(clippy::type_complexity)]
async fn register_wallets_to_revoke_with_revocation_codes(
    wias_per_wallet: Vec<usize>,
    user_state: &UserState<
        Repositories,
        StubWalletFlags,
        MockHsm<HsmError>,
        SigningKey,
        PostgresStatusListService<SigningKey, StubWalletFlags>,
    >,
    revocation_code_kid: &Kid,
) -> (Vec<(WalletId, RevocationCode)>, Vec<Vec<(Uuid, StatusClaim)>>) {
    let (wallets, wias): (Vec<(WalletId, RevocationCode)>, Vec<Vec<(Uuid, StatusClaim)>>) =
        join_all(wias_per_wallet.into_iter().map(async |wia_count| {
            let tx = user_state.repositories.begin_transaction().await.unwrap();
            let wallet_id: WalletId = random_string(10).into();

            let revocation_code = RevocationCode::new_random();
            let encrypted_revocation_code =
                encrypt_revocation_code(&user_state.wallet_user_hsm, revocation_code_kid, &revocation_code)
                    .await
                    .unwrap();

            // create a user with an encrypted revocation code we can later look up by revocation code
            let user_uuid = wallet_provider_persistence::wallet_user::create_wallet_user(
                &tx,
                WalletUserCreate {
                    wallet_id: wallet_id.clone(),
                    hw_pubkey: *SigningKey::generate().verifying_key(),
                    encrypted_pin_pubkey: WithKid {
                        value: encrypted_pin_key("key1").await,
                        kid: Kid::try_from("0").unwrap(),
                    },
                    attestation_date_time: Utc::now(),
                    attestation: WalletUserAttestationCreate::Apple {
                        data: random_bytes(64),
                        assertion_counter: apple_app_attest::AssertionCounter::default(),
                    },
                    encrypted_revocation_code,
                },
            )
            .await
            .unwrap();

            let mut wias: Vec<(Uuid, StatusClaim)> = vec![];
            for _ in 0..wia_count {
                let wia_id = Uuid::new_v4();
                let claim = user_state
                    .wia_status_list
                    .obtain_status_claims(wia_id, None, NonZeroUsize::MIN)
                    .await
                    .unwrap()
                    .into_iter()
                    .exactly_one()
                    .unwrap();
                wallet_user_wia::create(&tx, user_uuid, wia_id).await.unwrap();
                wias.push((wia_id, claim));
            }

            tx.commit().await.unwrap();
            ((wallet_id, revocation_code), wias)
        }))
        .await
        .into_iter()
        .unzip();

    (wallets, wias)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
#[rstest]
#[case(vec![1], vec![0])]
#[case(vec![4, 4, 4], vec![2])]
#[case(vec![4, 4, 4], vec![0, 1, 2])]
#[case(vec![0, 10, 10], vec![0])]
#[case(vec![0, 10, 10], vec![1])]
async fn test_revoke_wallet(#[case] wias_per_wallet: Vec<usize>, #[case] indices_to_revoke: Vec<usize>) {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, revocation_helper) = setup_state(&db_setup, publish_dir.clone()).await;

    let (wallets, wias) = register_wallets_with_wias(wias_per_wallet, &user_state).await;

    // all wallets should not be revoked
    verify_revocation(
        &wallets,
        None,
        wias.iter().flatten(),
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;

    let (wallet_ids_to_revoke, wallet_ids_not_to_revoke) = partition_by_indices(wallets, &indices_to_revoke);
    let wallet_ids_to_revoke = wallet_ids_to_revoke.into_iter().collect();
    revoke_wallets_by_wallet_id(
        &wallet_ids_to_revoke,
        &user_state,
        &MockTimeGenerator::default(),
        &MockAuditLog,
    )
    .await
    .unwrap();
    let (revoked_wia_ids, non_revoked_wia_ids) = partition_by_indices(wias, &indices_to_revoke);

    let revoked_wia_ids = revoked_wia_ids.into_iter().flatten().collect_vec();
    let non_revoked_wia_ids = non_revoked_wia_ids.into_iter().flatten().collect_vec();

    // check revoked wallets
    verify_revocation(
        wallet_ids_to_revoke.iter(),
        Some(RevocationReason::AdminRequest),
        revoked_wia_ids.iter(),
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Invalid,
    )
    .await;
    verify_revocation(
        wallet_ids_not_to_revoke.iter(),
        None,
        non_revoked_wia_ids.iter(),
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;

    // verify idempotency
    revoke_wallets_by_wallet_id(
        &wallet_ids_to_revoke,
        &user_state,
        &MockTimeGenerator::default(),
        &MockAuditLog,
    )
    .await
    .unwrap();
    verify_revocation(
        wallet_ids_to_revoke.iter(),
        Some(RevocationReason::AdminRequest),
        revoked_wia_ids.iter(),
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Invalid,
    )
    .await;
    verify_revocation(
        wallet_ids_not_to_revoke.iter(),
        None,
        non_revoked_wia_ids.iter(),
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_revoke_wallet_not_found() {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, revocation_helper) = setup_state(&db_setup, publish_dir.clone()).await;

    let (wallets, wias) = register_wallets_with_wias(vec![1], &user_state).await;
    let wias = wias.into_iter().flatten().collect_vec();

    // all wallets should not be revoked
    verify_revocation(
        &wallets,
        None,
        &wias,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;

    let non_existing_wallet_id = "non_existing_wallet_id".to_owned();
    let wallet_ids_to_revoke = HashSet::from([non_existing_wallet_id.clone().into()]);
    let err = revoke_wallets_by_wallet_id(
        &wallet_ids_to_revoke,
        &user_state,
        &MockTimeGenerator::default(),
        &MockAuditLog,
    )
    .await
    .unwrap_err();

    assert!(matches!(err, RevocationError::WalletIdsNotFound(missing_ids) if missing_ids == wallet_ids_to_revoke));

    let err = revoke_wallets_by_wallet_id(
        &wallet_ids_to_revoke
            .union(&wallets.iter().cloned().collect())
            .cloned()
            .collect(),
        &user_state,
        &MockTimeGenerator::default(),
        &MockAuditLog,
    )
    .await
    .unwrap_err();

    assert!(matches!(err, RevocationError::WalletIdsNotFound(missing_ids) if missing_ids == wallet_ids_to_revoke));

    // all wallets should not be revoked
    verify_revocation(
        &wallets,
        None,
        &wias,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_revoke_wallet_wia_error() {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, revocation_helper) = setup_state(&db_setup, publish_dir.clone()).await;

    let (wallets, wias) = register_wallets_with_wias(vec![1], &user_state).await;

    // all wallets should not be revoked
    verify_revocation(
        &wallets,
        None,
        wias.iter().flatten(),
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;

    drop(temp_dir); // remove publish dir to cause error in WIA revocation

    let err = revoke_wallets_by_wallet_id(
        &wallets.iter().cloned().collect(),
        &user_state,
        &MockTimeGenerator::default(),
        &MockAuditLog,
    )
    .await
    .unwrap_err();

    assert!(matches!(err, RevocationError::WiaRevocation(_)));

    // all wallets should still be revoked, but the TSL is not published
    verify_revocation(
        &wallets,
        Some(RevocationReason::AdminRequest),
        wias.iter().flatten(),
        None, // no publish dir available anymore
        &user_state,
        &revocation_helper,
        StatusType::Invalid,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_revoke_wallet_by_revocation_code() {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, revocation_helper) = setup_state(&db_setup, publish_dir.clone()).await;

    let (wallets_with_codes, wias) =
        register_wallets_to_revoke_with_revocation_codes(vec![4], &user_state, &REVOCATION_CODE_ENCRYPTION_KID).await;

    let (wallet_id, revocation_code) = wallets_with_codes.into_iter().exactly_one().unwrap();
    let wias = wias.into_iter().flatten().collect_vec();

    // wallet should not be revoked initially
    verify_revocation(
        std::iter::once(&wallet_id),
        None,
        &wias,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;

    // revoke the wallet; use a fixed time so we can assert on the return value
    let first_time_gen = MockTimeGenerator::epoch();
    let revocation_date_time = revoke_wallet_by_revocation_code::<_, _, _, _>(
        revocation_code.clone(),
        &revocation_code_kids(),
        &user_state,
        &first_time_gen,
        &MockAuditLog,
    )
    .await
    .unwrap();

    // wallet should be revoked
    verify_revocation(
        std::iter::once(&wallet_id),
        Some(RevocationReason::UserRequest),
        &wias,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Invalid,
    )
    .await;

    // verify idempotency: revoking again with a *different* time should return the originally
    // stored datetime, not the new one
    let second_time_gen = MockTimeGenerator::default();
    let idempotent_date_time = revoke_wallet_by_revocation_code::<_, _, _, _>(
        revocation_code,
        &revocation_code_kids(),
        &user_state,
        &second_time_gen,
        &MockAuditLog,
    )
    .await
    .unwrap();

    assert_eq!(idempotent_date_time, revocation_date_time);

    // wallet should still be revoked
    verify_revocation(
        std::iter::once(&wallet_id),
        Some(RevocationReason::UserRequest),
        &wias,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Invalid,
    )
    .await;
}

/// A wallet that registered before a key rollover has its revocation code stored under the previous key. Its
/// revocation code should keep working for as long as that key is configured as the previous one.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_revoke_wallet_by_revocation_code_previous_key() {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, revocation_helper) = setup_state(&db_setup, publish_dir.clone()).await;

    let (wallets_with_codes, wias) =
        register_wallets_to_revoke_with_revocation_codes(vec![1], &user_state, &REVOCATION_CODE_ENCRYPTION_KID).await;
    let (wallet_id, revocation_code) = wallets_with_codes.into_iter().exactly_one().unwrap();
    let wias = wias.into_iter().flatten().collect_vec();

    let kids_after_rollover = rolled_over_revocation_code_kids(&user_state.wallet_user_hsm).await;

    revoke_wallet_by_revocation_code::<_, _, _, _>(
        revocation_code,
        &kids_after_rollover,
        &user_state,
        &MockTimeGenerator::default(),
        &MockAuditLog,
    )
    .await
    .expect("revocation code stored under the previous key should be found");

    verify_revocation(
        std::iter::once(&wallet_id),
        Some(RevocationReason::UserRequest),
        &wias,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Invalid,
    )
    .await;
}

/// Once the previous key is no longer configured, revocation codes stored under it are no longer found.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_revoke_wallet_by_revocation_code_retired_key() {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, _) = setup_state(&db_setup, publish_dir).await;

    let (wallets_with_codes, _) =
        register_wallets_to_revoke_with_revocation_codes(vec![1], &user_state, &REVOCATION_CODE_ENCRYPTION_KID).await;
    let (_, revocation_code) = wallets_with_codes.into_iter().exactly_one().unwrap();

    let kids_after_retirement = KidPair {
        previous: None,
        ..rolled_over_revocation_code_kids(&user_state.wallet_user_hsm).await
    };

    let err = revoke_wallet_by_revocation_code::<_, _, _, _>(
        revocation_code,
        &kids_after_retirement,
        &user_state,
        &MockTimeGenerator::default(),
        &MockAuditLog,
    )
    .await
    .unwrap_err();

    assert_matches!(err, RevocationError::RevocationCodeNotFound(_));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_revoke_wallet_by_revocation_code_not_found() {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, revocation_helper) = setup_state(&db_setup, publish_dir.clone()).await;

    let (_wallets_with_codes, wias) =
        register_wallets_to_revoke_with_revocation_codes(vec![1], &user_state, &REVOCATION_CODE_ENCRYPTION_KID).await;
    let wias = wias.into_iter().flatten().collect_vec();

    let bogus_code = RevocationCode::new_random();

    let err = revoke_wallet_by_revocation_code::<_, _, _, _>(
        bogus_code.clone(),
        &revocation_code_kids(),
        &user_state,
        &MockTimeGenerator::default(),
        &MockAuditLog,
    )
    .await
    .unwrap_err();

    assert!(matches!(
        err,
        RevocationError::RevocationCodeNotFound(code) if code == bogus_code.to_string()
    ));

    // sanity: nothing should have been revoked
    // (we don't have wallet ids here; verify via WIA status still valid)
    verify_revocation(
        std::iter::empty::<&WalletId>(),
        None,
        &wias,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_revoke_wallet_by_revocation_code_hsm_error() {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, _) = setup_state(&db_setup, publish_dir).await;

    // remove one of the two keys, so that encrypting the revocation code will fail
    user_state
        .wallet_user_hsm
        .remove_symmetric_key(&revocation_code_key_identifiers(&REVOCATION_CODE_ENCRYPTION_KID).mac_key);

    let err = revoke_wallet_by_revocation_code::<_, _, _, _>(
        RevocationCode::new_random(),
        &revocation_code_kids(),
        &user_state,
        &MockTimeGenerator::default(),
        &MockAuditLog,
    )
    .await
    .unwrap_err();

    assert_matches!(err, RevocationError::RevocationCodeEncryption(_));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_revoke_wallet_by_revocation_code_wia_error() {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, revocation_helper) = setup_state(&db_setup, publish_dir.clone()).await;

    let (wallets_with_codes, wias) =
        register_wallets_to_revoke_with_revocation_codes(vec![1], &user_state, &REVOCATION_CODE_ENCRYPTION_KID).await;
    let wias = wias.into_iter().flatten().collect_vec();

    // all wallets should not be revoked
    let wallet_ids: Vec<WalletId> = wallets_with_codes.iter().map(|(id, _)| id.clone()).collect();
    verify_revocation(
        &wallet_ids,
        None,
        &wias,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;

    drop(temp_dir); // remove publish dir to cause error in WIA revocation

    let (_wallet_id, revocation_code) = wallets_with_codes.into_iter().exactly_one().unwrap();

    let err = revoke_wallet_by_revocation_code::<_, _, _, _>(
        revocation_code,
        &revocation_code_kids(),
        &user_state,
        &MockTimeGenerator::default(),
        &MockAuditLog,
    )
    .await
    .unwrap_err();

    assert!(matches!(err, RevocationError::WiaRevocation(_)));

    // wallet should still be revoked in storage; WIA batches revoked too, but TSL publishing failed
    verify_revocation(
        &wallet_ids,
        Some(RevocationReason::UserRequest),
        &wias,
        None, // publish dir is gone
        &user_state,
        &revocation_helper,
        StatusType::Invalid,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_revoke_wallet_by_recovery_code() {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, revocation_helper) = setup_state(&db_setup, publish_dir.clone()).await;

    let (wallet_ids, wias) = register_wallets_with_wias(vec![1, 1, 1], &user_state).await;

    // wallet should not be revoked initially
    verify_revocation(
        &wallet_ids,
        None,
        wias.iter().flatten(),
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;

    let (revoked_wallet_ids, non_revoked_wallet_ids) = partition_by_indices(wallet_ids, &[0, 1]);
    let (revoked_wia_ids, non_revoked_wia_ids) = partition_by_indices(wias, &[0, 1]);

    let revoked_wia_ids = revoked_wia_ids.into_iter().flatten().collect_vec();
    let non_revoked_wia_ids = non_revoked_wia_ids.into_iter().flatten().collect_vec();

    let recovery_code: RecoveryCode = random_string(32).into();
    join_all(revoked_wallet_ids.iter().map(async |wallet_id| {
        let tx = user_state.repositories.begin_transaction().await.unwrap();
        user_state
            .repositories
            .store_recovery_code(&tx, wallet_id, recovery_code.clone())
            .await
            .unwrap();

        tx.commit().await.unwrap();
    }))
    .await;
    join_all(non_revoked_wallet_ids.iter().map(async |wallet_id| {
        let tx = user_state.repositories.begin_transaction().await.unwrap();
        user_state
            .repositories
            .store_recovery_code(&tx, wallet_id, random_string(32).into())
            .await
            .unwrap();

        tx.commit().await.unwrap();
    }))
    .await;

    // revoke the wallets
    revoke_wallets_by_recovery_code(
        &recovery_code,
        &user_state,
        &MockTimeGenerator::default(),
        &MockAuditLog,
    )
    .await
    .unwrap();

    // wallets should be revoked
    verify_revocation(
        &revoked_wallet_ids,
        Some(RevocationReason::AdminRequest),
        &revoked_wia_ids,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Invalid,
    )
    .await;
    // other wallets should not be revoked
    verify_revocation(
        &non_revoked_wallet_ids,
        None,
        &non_revoked_wia_ids,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;

    // revoke the wallets again
    revoke_wallets_by_recovery_code(
        &recovery_code,
        &user_state,
        &MockTimeGenerator::default(),
        &MockAuditLog,
    )
    .await
    .unwrap();

    verify_revocation(
        &revoked_wallet_ids,
        Some(RevocationReason::AdminRequest),
        &revoked_wia_ids,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Invalid,
    )
    .await;
    verify_revocation(
        &non_revoked_wallet_ids,
        None,
        &non_revoked_wia_ids,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_revoke_wallets_by_recovery_code_list() {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, revocation_helper) = setup_state(&db_setup, publish_dir.clone()).await;

    let (wallet_ids, wias) = register_wallets_with_wias(vec![1, 1, 1, 1], &user_state).await;

    // Wallets 0 and 1 share the first code, wallet 2 has the second code, wallet 3 has no recovery code.
    let code_a: RecoveryCode = random_string(32).into();
    let code_b: RecoveryCode = random_string(32).into();
    for (wallet_id, code) in [
        (&wallet_ids[0], &code_a),
        (&wallet_ids[1], &code_a),
        (&wallet_ids[2], &code_b),
    ] {
        let tx = user_state.repositories.begin_transaction().await.unwrap();
        user_state
            .repositories
            .store_recovery_code(&tx, wallet_id, code.clone())
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }

    // A third code that no wallet has, which should still be counted, as 0.
    let unused_code: RecoveryCode = random_string(32).into();
    let recovery_codes: VecNonEmptyUnique<RecoveryCode> =
        vec_nonempty![code_a.clone(), code_b.clone(), unused_code.clone()].into();
    let revoked_wallets =
        system_revoke_wallets_by_recovery_code_list(&recovery_codes, &user_state, &MockTimeGenerator::default())
            .await
            .unwrap();

    assert_eq!(revoked_wallets, 3);

    let (revoked_wallet_ids, non_revoked_wallet_ids) = partition_by_indices(wallet_ids, &[0, 1, 2]);
    let (revoked_wia_ids, non_revoked_wia_ids) = partition_by_indices(wias, &[0, 1, 2]);
    let revoked_wia_ids = revoked_wia_ids.into_iter().flatten().collect_vec();
    let non_revoked_wia_ids = non_revoked_wia_ids.into_iter().flatten().collect_vec();

    verify_revocation(
        &revoked_wallet_ids,
        Some(RevocationReason::AdminRequest),
        &revoked_wia_ids,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Invalid,
    )
    .await;
    verify_revocation(
        &non_revoked_wallet_ids,
        None,
        &non_revoked_wia_ids,
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_list_and_remove_denied_recovery_codes_service() {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, _) = setup_state(&db_setup, publish_dir).await;

    let recovery_code: RecoveryCode = random_string(64).into();

    // add recovery code to deny list
    let tx = user_state.repositories.begin_transaction().await.unwrap();
    user_state
        .repositories
        .deny_recovery_codes(&tx, &vec_nonempty![recovery_code.clone()].into())
        .await
        .unwrap();
    tx.commit().await.unwrap();

    // the list should include the added recovery code
    let denied = wallet_provider_service::revocation::list_denied_recovery_codes(&user_state)
        .await
        .unwrap();
    assert!(denied.contains(&recovery_code));

    wallet_provider_service::revocation::remove_denied_recovery_code(&user_state, &recovery_code)
        .await
        .unwrap();

    // after removal the code should no longer be listed
    let denied = wallet_provider_service::revocation::list_denied_recovery_codes(&user_state)
        .await
        .unwrap();
    assert!(!denied.contains(&recovery_code));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_remove_nonexistent_denied_recovery_code_service() {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, _) = setup_state(&db_setup, publish_dir).await;

    let recovery_code = random_string(64).into();

    // removing a non-existent recovery code should return RevocationCodeNotFound
    let err = wallet_provider_service::revocation::remove_denied_recovery_code(&user_state, &recovery_code)
        .await
        .unwrap_err();

    assert!(matches!(
        err,
        RevocationError::RecoveryCodeNotFound(code) if code == recovery_code
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_remove_denied_recovery_codes_service() {
    let db_setup = DbSetup::create().await;
    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, _) = setup_state(&db_setup, publish_dir).await;

    let recovery_codes = vec_nonempty![random_string(64).into(), random_string(64).into()].into();

    let tx = user_state.repositories.begin_transaction().await.unwrap();
    user_state
        .repositories
        .deny_recovery_codes(&tx, &recovery_codes)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let unblocked = wallet_provider_service::revocation::remove_denied_recovery_codes(&user_state, &recovery_codes)
        .await
        .unwrap();
    assert_eq!(unblocked, 2);

    // the committed change must be visible outside the transaction
    let denied = wallet_provider_service::revocation::list_denied_recovery_codes(&user_state)
        .await
        .unwrap();
    assert!(recovery_codes.iter().all(|code| !denied.contains(code)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_revoke_solution() {
    let db_setup = DbSetup::create_clean_only([DbName::WalletProvider]).await;
    let _clear_flags = clear_flags_dropper(&db_setup);

    let temp_dir = tempfile::tempdir().unwrap();
    let publish_dir = PublishDir::try_new(temp_dir.path().to_path_buf()).unwrap();
    let (user_state, revocation_helper) = setup_state(&db_setup, publish_dir.clone()).await;

    let (wallet_ids, wias) = register_wallets_with_wias(vec![1, 1, 1], &user_state).await;

    // wallet should not be revoked initially
    verify_revocation(
        &wallet_ids,
        None,
        wias.iter().flatten(),
        Some(&publish_dir),
        &user_state,
        &revocation_helper,
        StatusType::Valid,
    )
    .await;

    // revoke solution
    revoke_solution(&user_state, &MockAuditLog).await.unwrap();

    // flag should return revoked solution
    assert!(user_state.flags.solution_is_revoked());

    // wias should be revoked
    join_all(wias.iter().flatten().map(async |(_, wia_claim)| {
        // since the status list is not served in this test, we read it directly from disk
        let status_type = status_type_for_claim(wia_claim, &publish_dir).await;
        assert_eq!(status_type, StatusType::Invalid);
    }))
    .await;
}
