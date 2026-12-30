use std::assert_matches;
use std::collections::HashSet;

use android_attest::attestation_extension::key_attestation::OsVersion;
use android_attest::attestation_extension::key_attestation::PatchLevel;
use apple_app_attest::AssertionCounter;
use chrono::SubsecRound;
use chrono::Utc;
use crypto::kid::Kid;
use crypto::utils::random_bytes;
use crypto::utils::random_string;
use db_test::DbSetup;
use hsm::model::encrypted::Encrypted;
use hsm::model::encrypted::SivEncrypted;
use p256::ecdsa::VerifyingKey;
use p256::pkcs8::EncodePublicKey;
use sea_orm::EntityTrait;
use sea_orm::Set;
use uuid::Uuid;
use wallet_account::messages::errors::RevocationReason;
use wallet_provider_domain::model::QueryResult;
use wallet_provider_domain::model::wallet_user::AndroidHardwareIdentifiers;
use wallet_provider_domain::model::wallet_user::RecoveryCode;
use wallet_provider_domain::model::wallet_user::WalletId;
use wallet_provider_domain::model::wallet_user::WalletUserAttestation;
use wallet_provider_domain::model::wallet_user::WalletUserState;
use wallet_provider_domain::model::wallet_user::WithKid;
use wallet_provider_domain::repository::Committable;
use wallet_provider_domain::repository::PersistenceError;
use wallet_provider_domain::repository::TransactionStarter;
use wallet_provider_domain::repository::WalletUserRepository;
use wallet_provider_persistence::PersistenceConnection;
use wallet_provider_persistence::database::Db;
use wallet_provider_persistence::entity::wallet_user;
use wallet_provider_persistence::entity::wallet_user_android_attestation;
use wallet_provider_persistence::repositories::Repositories;
use wallet_provider_persistence::test::WalletDeviceVendor;
use wallet_provider_persistence::test::create_wallet_user_with_random_keys;
use wallet_provider_persistence::test::db_from_setup;
use wallet_provider_persistence::test::encrypted_pin_key;
use wallet_provider_persistence::transaction;
use wallet_provider_persistence::wallet_user::clear_instruction_challenge;
use wallet_provider_persistence::wallet_user::commit_pin_change;
use wallet_provider_persistence::wallet_user::find_wallet_user_by_wallet_id;
use wallet_provider_persistence::wallet_user::has_multiple_active_accounts_by_recovery_code;
use wallet_provider_persistence::wallet_user::list_wallets;
use wallet_provider_persistence::wallet_user::register_unsuccessful_pin_entry;
use wallet_provider_persistence::wallet_user::reset_wallet_user_state;
use wallet_provider_persistence::wallet_user::rollback_pin_change;
use wallet_provider_persistence::wallet_user::store_recovery_code;
use wallet_provider_persistence::wallet_user::transition_wallet_user_state;
use wallet_provider_persistence::wallet_user::update_apple_assertion_counter;
use wallet_provider_persistence::wallet_user_wia;

pub mod common;

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_create_wallet_user() {
    let db_setup = DbSetup::create().await;
    let (_db, _wallet_user_id, wallet_id, wallet_user) =
        common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;
    assert_eq!(wallet_id, wallet_user.wallet_id.into());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_list_wallets() {
    let db_setup = DbSetup::create().await;
    let (db, _wallet_user_id, wallet_id, _) = common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;
    let wallets = list_wallets(&db).await.unwrap();
    assert!(wallets.iter().any(|w| w.wallet_id == wallet_id));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_find_wallet_user_state_by_wallet_id() {
    let db_setup = DbSetup::create().await;
    let (db, wallet_user_id, wallet_id, _) = common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;
    let repositories = Repositories::from(db);
    let transaction = repositories.begin_transaction().await.unwrap();

    let state = repositories
        .find_wallet_user_state_by_wallet_id(&transaction, &wallet_id)
        .await
        .unwrap();
    assert_matches!(state, QueryResult::Found(state) if *state == WalletUserState::Active);

    transition_wallet_user_state(
        &transaction,
        wallet_user_id,
        WalletUserState::Active,
        WalletUserState::Blocked,
    )
    .await
    .unwrap();

    // Find state of provisioned wallet user, should return found state
    let state = repositories
        .find_wallet_user_state_by_wallet_id(&transaction, &wallet_id)
        .await
        .unwrap();
    assert_matches!(state, QueryResult::Found(state) if *state == WalletUserState::Blocked);

    // Find state of unknown user should return not found
    let missing = repositories
        .find_wallet_user_state_by_wallet_id(&transaction, &WalletId::from("unknown".to_owned()))
        .await
        .unwrap();
    assert_matches!(missing, QueryResult::NotFound);

    transaction.commit().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_find_wallet_user_by_wallet_id() {
    let db_setup = DbSetup::create().await;
    let (db, wallet_user_id, wallet_id, wallet_user_model) =
        common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;

    // A wallet user that does not have an instruction challenge associated with it should be found.
    let wallet_user_result = find_wallet_user_by_wallet_id(&db, &wallet_id)
        .await
        .expect("finding wallet user by wallet id should succeed");

    assert_matches!(wallet_user_result, QueryResult::Found(_));

    let wallet_user = wallet_user_result.unwrap_found();

    assert_eq!(wallet_user.id, wallet_user_id);
    assert_eq!(wallet_user.wallet_id, wallet_id);
    assert_eq!(
        wallet_user.hw_pubkey.to_public_key_der().unwrap().as_bytes(),
        &wallet_user_model.hw_pubkey_der
    );
    assert!(wallet_user.instruction_challenge.is_none());
    assert_matches!(wallet_user.attestation, WalletUserAttestation::Apple { .. });

    // After generating a random instruction challenge, this should be found together with the user.
    common::create_instruction_challenge_with_random_data(&db, &wallet_id).await;

    let wallet_user_result = find_wallet_user_by_wallet_id(&db, &wallet_id)
        .await
        .expect("finding wallet user by wallet id should succeed");

    assert_matches!(wallet_user_result, QueryResult::Found(_));

    let wallet_user = wallet_user_result.unwrap_found();

    assert!(wallet_user.instruction_challenge.is_some());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_find_wallet_user_by_revocation_code() {
    let db_setup = DbSetup::create().await;
    let (db, wallet_user_id, _wallet_id, wallet_user_model) =
        common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;

    let repositories = Repositories::from(db);
    let transaction = repositories.begin_transaction().await.unwrap();

    let encrypted_revocation_code = SivEncrypted::dangerous_from_storage(wallet_user_model.encrypted_revocation_code);
    let kid = Kid::try_from(wallet_user_model.revocation_code_kid).unwrap();
    let other_kid = Kid::try_from(format!("not_{}", kid.as_ref())).unwrap();

    let found = repositories
        .find_wallet_user_by_revocation_code(
            &transaction,
            &[WithKid {
                value: encrypted_revocation_code.clone(),
                kid: kid.clone(),
            }],
        )
        .await
        .unwrap();
    assert_matches!(found, QueryResult::Found(user) if user.id == wallet_user_id);

    // During key rollover, the revocation code is looked up under both the current and the previous key.
    let found = repositories
        .find_wallet_user_by_revocation_code(
            &transaction,
            &[
                WithKid {
                    value: SivEncrypted::dangerous_from_storage(random_bytes(32)),
                    kid: other_kid.clone(),
                },
                WithKid {
                    value: encrypted_revocation_code.clone(),
                    kid,
                },
            ],
        )
        .await
        .unwrap();
    assert_matches!(found, QueryResult::Found(user) if user.id == wallet_user_id);

    // The ciphertext only matches together with the kid of the key it was encrypted with.
    let found = repositories
        .find_wallet_user_by_revocation_code(
            &transaction,
            &[WithKid {
                value: encrypted_revocation_code,
                kid: other_kid,
            }],
        )
        .await
        .unwrap();
    assert_matches!(found, QueryResult::NotFound);

    let found = repositories
        .find_wallet_user_by_revocation_code(&transaction, &[])
        .await
        .unwrap();
    assert_matches!(found, QueryResult::NotFound);

    transaction.commit().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_create_wallet_user_transaction_commit() {
    let db_setup = DbSetup::create().await;
    let db = db_from_setup(&db_setup).await;

    let transaction = transaction::begin_transaction(&db)
        .await
        .expect("Could not begin transaction");

    let wallet_id: WalletId = random_string(32).into();

    let wallet_user_id =
        create_wallet_user_with_random_keys(&transaction, WalletDeviceVendor::Apple, wallet_id.clone()).await;

    let maybe_wallet_user = common::find_wallet_user(&db, wallet_user_id).await;

    assert!(maybe_wallet_user.is_none());

    transaction
        .commit()
        .await
        .expect("Could not commit wallet user transaction");

    let wallet_user = common::find_wallet_user(&db, wallet_user_id)
        .await
        .expect("Wallet user not found");

    assert_eq!(wallet_id.as_ref(), &wallet_user.wallet_id);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_create_wallet_user_transaction_rollback() {
    let db_setup = DbSetup::create().await;
    let db = db_from_setup(&db_setup).await;
    let wallet_id: WalletId = random_string(32).into();

    let wallet_user_id = {
        let transaction = transaction::begin_transaction(&db)
            .await
            .expect("Could not begin transaction");

        create_wallet_user_with_random_keys(&transaction, WalletDeviceVendor::Apple, wallet_id).await
    };

    let maybe_wallet_user = common::find_wallet_user(&db, wallet_user_id).await;

    assert!(maybe_wallet_user.is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_insert_instruction_challenge_on_conflict() {
    let db_setup = DbSetup::create().await;
    let (db, wallet_user_id, wallet_id, _wallet_user) =
        common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;

    let challenges = common::find_instruction_challenges_by_wallet_id(&db, &wallet_id).await;
    assert!(challenges.is_empty());

    // insert an instruction challenge for the first time, we should only find that one afterwards
    common::create_instruction_challenge_with_random_data(&db, &wallet_id).await;
    let challenges = common::find_instruction_challenges_by_wallet_id(&db, &wallet_id).await;
    assert_eq!(challenges.len(), 1);
    assert_eq!(challenges[0].wallet_user_id, wallet_user_id.clone());

    let og_id = challenges[0].id;
    common::create_instruction_challenge_with_random_data(&db, &wallet_id).await;

    // insert another instruction challenge, this should update the bytes and expiration date in the first one
    let challenges = common::find_instruction_challenges_by_wallet_id(&db, &wallet_id).await;
    assert_eq!(challenges.len(), 1);
    assert_eq!(challenges[0].wallet_user_id, wallet_user_id);
    // as the challenge should be updated, its ID stays the same
    assert_eq!(challenges[0].id, og_id);

    clear_instruction_challenge(&db, &wallet_id)
        .await
        .expect("Could not clear instruction challenges");

    // after clearing it, we should not find any challenges anymore
    let challenges = common::find_instruction_challenges_by_wallet_id(&db, &wallet_id).await;
    assert_eq!(challenges.len(), 0);

    common::create_instruction_challenge_with_random_data(&db, &wallet_id).await;

    // insert an instruction challenge for the second time, we should only find that one afterwards
    let challenges = common::find_instruction_challenges_by_wallet_id(&db, &wallet_id).await;
    assert_eq!(challenges.len(), 1);
    assert_eq!(challenges[0].wallet_user_id, wallet_user_id);
    // this time a new challenge is injected, so the ID should be changed
    assert_ne!(challenges[0].id, og_id);

    // create a second wallet
    let wallet_id2: WalletId = random_string(32).into();
    let wallet_user_id2 =
        create_wallet_user_with_random_keys(&db, WalletDeviceVendor::Google, wallet_id2.clone()).await;

    let challenges = common::find_instruction_challenges_by_wallet_id(&db, &wallet_id).await;
    assert_eq!(challenges.len(), 1);
    assert_eq!(challenges[0].wallet_user_id, wallet_user_id.clone());

    let challenges = common::find_instruction_challenges_by_wallet_id(&db, &wallet_id2).await;
    assert!(challenges.is_empty());

    // insert an instruction challenge for our second wallet, we should only find one per wallet
    common::create_instruction_challenge_with_random_data(&db, &wallet_id2).await;
    let challenges = common::find_instruction_challenges_by_wallet_id(&db, &wallet_id2).await;
    assert_eq!(challenges.len(), 1);
    assert_eq!(challenges[0].wallet_user_id, wallet_user_id2.clone());

    let challenges = common::find_instruction_challenges_by_wallet_id(&db, &wallet_id).await;
    assert_eq!(challenges.len(), 1);
    assert_eq!(challenges[0].wallet_user_id, wallet_user_id.clone());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_register_unsuccessful_pin_entry() {
    let db_setup = DbSetup::create().await;
    let (db, wallet_user_id, wallet_id, before) = common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;
    assert!(before.last_unsuccessful_pin.is_none());

    let timestamp = Utc::now();
    register_unsuccessful_pin_entry(&db, &wallet_id, false, timestamp)
        .await
        .expect("Could register unsuccessful pin entry");

    let after = common::find_wallet_user(&db, wallet_user_id).await.unwrap();

    assert_eq!(before.pin_entries + 1, after.pin_entries);
    assert_eq!(timestamp.trunc_subsecs(6), after.last_unsuccessful_pin.unwrap());
}

async fn do_change_pin(
    db_setup: &DbSetup,
) -> (
    Db,
    Uuid,
    WalletId,
    WithKid<Encrypted<VerifyingKey>>,
    wallet_user::Model,
    wallet_user::Model,
) {
    let (db, wallet_user_id, wallet_id, before) = common::create_test_user(db_setup, WalletDeviceVendor::Apple).await;

    let new_pin = WithKid {
        value: encrypted_pin_key("new_pin_1").await,
        kid: Kid::try_from("0").unwrap(),
    };

    wallet_provider_persistence::wallet_user::change_pin(&db, &wallet_id, new_pin.clone(), WalletUserState::Active)
        .await
        .expect("Could register unsuccessful pin entry");

    let after = common::find_wallet_user(&db, wallet_user_id).await.unwrap();

    assert_eq!(
        after.encrypted_previous_pin_pubkey_sec1.clone().unwrap(),
        before.encrypted_pin_pubkey_sec1,
    );
    assert_eq!(after.previous_pin_pubkey_iv.clone().unwrap(), before.pin_pubkey_iv);
    assert_eq!(after.previous_pin_pubkey_kid.clone().unwrap(), before.pin_pubkey_kid);

    assert_eq!(after.encrypted_pin_pubkey_sec1, new_pin.value.clone().data);
    assert_eq!(after.pin_pubkey_iv, new_pin.value.clone().iv.0);
    assert_eq!(&after.pin_pubkey_kid, new_pin.kid.as_ref());

    let previous_pin = find_wallet_user_by_wallet_id(&db, &wallet_id)
        .await
        .unwrap()
        .unwrap_found()
        .encrypted_previous_pin_pubkey
        .expect("wallet user should have a previous PIN public key");

    assert_eq!(previous_pin.value.data, before.encrypted_pin_pubkey_sec1);
    assert_eq!(previous_pin.value.iv.0, before.pin_pubkey_iv);
    assert_eq!(previous_pin.kid.as_ref(), before.pin_pubkey_kid);

    (db, wallet_user_id, wallet_id, new_pin, before, after)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_change_pin_and_commit() {
    let db_setup = DbSetup::create().await;
    let (db, wallet_user_id, wallet_id, new_pin, _before_pin_change, _after_pin_change) =
        do_change_pin(&db_setup).await;

    commit_pin_change(&db, &wallet_id).await.unwrap();

    let after_commit = common::find_wallet_user(&db, wallet_user_id).await.unwrap();

    assert!(after_commit.encrypted_previous_pin_pubkey_sec1.is_none());
    assert!(after_commit.previous_pin_pubkey_iv.is_none());
    assert!(after_commit.previous_pin_pubkey_kid.is_none());
    assert_eq!(after_commit.encrypted_pin_pubkey_sec1, new_pin.value.clone().data);
    assert_eq!(after_commit.pin_pubkey_iv, new_pin.value.iv.0);
    assert_eq!(after_commit.pin_pubkey_kid, new_pin.kid.into_inner());

    let wallet_user = find_wallet_user_by_wallet_id(&db, &wallet_id)
        .await
        .unwrap()
        .unwrap_found();

    assert!(wallet_user.encrypted_previous_pin_pubkey.is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_rollback_pin() {
    let db_setup = DbSetup::create().await;
    let (db, wallet_user_id, wallet_id, _new_pin, before_pin_change, _after_pin_change) =
        do_change_pin(&db_setup).await;

    rollback_pin_change(&db, &wallet_id).await.unwrap();

    let after_rollback = common::find_wallet_user(&db, wallet_user_id).await.unwrap();

    assert!(after_rollback.encrypted_previous_pin_pubkey_sec1.is_none());
    assert!(after_rollback.previous_pin_pubkey_iv.is_none());
    assert!(after_rollback.previous_pin_pubkey_kid.is_none());
    assert_eq!(
        after_rollback.encrypted_pin_pubkey_sec1,
        before_pin_change.encrypted_pin_pubkey_sec1
    );
    assert_eq!(after_rollback.pin_pubkey_iv, before_pin_change.pin_pubkey_iv);
    assert_eq!(after_rollback.pin_pubkey_kid, before_pin_change.pin_pubkey_kid);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_update_apple_assertion_counter() {
    let db_setup = DbSetup::create().await;
    let (db, _wallet_user_id, wallet_id, _wallet_user_model) =
        common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;
    let (_, _, other_wallet_id, _) = common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;

    // Each of the two users created above should start out with an assertion counter of 0.
    let wallet_user = find_wallet_user_by_wallet_id(&db, &wallet_id).await.unwrap();
    let other_wallet_user = find_wallet_user_by_wallet_id(&db, &other_wallet_id).await.unwrap();

    match (wallet_user, other_wallet_user) {
        (QueryResult::Found(wallet_user), QueryResult::Found(other_wallet_user)) => {
            assert_matches!(
                wallet_user.attestation,
                WalletUserAttestation::Apple { assertion_counter } if *assertion_counter == 0
            );
            assert_matches!(
                other_wallet_user.attestation,
                WalletUserAttestation::Apple { assertion_counter } if *assertion_counter == 0
            );
        }
        _ => panic!(),
    };

    // After updating the assertion counter for the first user it
    // should be changed, while the other one should remain at 0.
    update_apple_assertion_counter(&db, &wallet_id, AssertionCounter::from(1337))
        .await
        .expect("updating apple assertion could succeed");

    let wallet_user = find_wallet_user_by_wallet_id(&db, &wallet_id).await.unwrap();
    let other_wallet_user = find_wallet_user_by_wallet_id(&db, &other_wallet_id).await.unwrap();

    match (wallet_user, other_wallet_user) {
        (QueryResult::Found(wallet_user), QueryResult::Found(other_wallet_user)) => {
            assert_matches!(
                wallet_user.attestation,
                WalletUserAttestation::Apple { assertion_counter } if *assertion_counter == 1337
            );
            assert_matches!(
                other_wallet_user.attestation,
                WalletUserAttestation::Apple { assertion_counter } if *assertion_counter == 0
            );
        }
        _ => panic!(),
    };
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_create_wallet_user_android_attestations() {
    let db_setup = DbSetup::create().await;
    let (db, _wallet_user_id, wallet_id, wallet_user_model) =
        common::create_test_user(&db_setup, WalletDeviceVendor::Google).await;

    assert_eq!(wallet_id.as_ref(), &wallet_user_model.wallet_id);

    let wallet_user_result = find_wallet_user_by_wallet_id(&db, &wallet_id).await.unwrap();

    let QueryResult::Found(wallet_user) = wallet_user_result else {
        panic!();
    };
    assert_matches!(
        wallet_user.attestation,
        WalletUserAttestation::Android {
            identifiers: AndroidHardwareIdentifiers {
                brand: Some(brand),
                model: Some(model),
                os_version: Some(os_version),
                os_patch_level: Some(os_patch_level),
            }
        } if brand == "Brand Name" &&
            model == "Model Name" &&
            os_version == OsVersion {
                    major: 3,
                    minor: 2,
                    sub_minor: 1,
                } &&
            os_patch_level == PatchLevel {
                year: 2026,
                month: 1,
            }
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_find_android_wallet_user_without_hardware_identifiers() {
    let db_setup = DbSetup::create().await;
    let (db, _, wallet_id, _) = common::create_test_user(&db_setup, WalletDeviceVendor::Google).await;

    wallet_user_android_attestation::Entity::update_many()
        .set(wallet_user_android_attestation::ActiveModel {
            brand: Set(None),
            model: Set(None),
            os_version: Set(None),
            os_patch_level: Set(None),
            ..Default::default()
        })
        .exec(db.connection())
        .await
        .unwrap();

    let wallet_user = find_wallet_user_by_wallet_id(&db, &wallet_id)
        .await
        .unwrap()
        .unwrap_found();

    assert_matches!(
        wallet_user.attestation,
        WalletUserAttestation::Android {
            identifiers: AndroidHardwareIdentifiers {
                brand: None,
                model: None,
                os_version: None,
                os_patch_level: None,
            }
        }
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_transition_wallet_user_state() {
    let db_setup = DbSetup::create().await;
    let (db, wallet_user_id, wallet_id, user) = common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;

    assert_eq!(user.state, WalletUserState::Active.to_string());

    transition_wallet_user_state(
        &db,
        wallet_user_id,
        WalletUserState::Active,
        WalletUserState::RecoveringPin,
    )
    .await
    .unwrap();

    let user = find_wallet_user_by_wallet_id(&db, &wallet_id)
        .await
        .unwrap()
        .unwrap_found();

    assert_eq!(user.state, WalletUserState::RecoveringPin);

    // Does not transition state when coming from different state
    let err = transition_wallet_user_state(
        &db,
        wallet_user_id,
        WalletUserState::Transferred,
        WalletUserState::Active,
    )
    .await
    .expect_err("Could not transition state");
    assert_matches!(err, PersistenceError::NoRowsUpdated);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_reset_wallet_user_state() {
    let db_setup = DbSetup::create().await;
    let (db, wallet_user_id, wallet_id, user) = common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;

    assert_eq!(user.state, WalletUserState::Active.to_string());

    transition_wallet_user_state(
        &db,
        wallet_user_id,
        WalletUserState::Active,
        WalletUserState::Transferring,
    )
    .await
    .unwrap();

    reset_wallet_user_state(&db, wallet_user_id).await.unwrap();

    let user = find_wallet_user_by_wallet_id(&db, &wallet_id)
        .await
        .unwrap()
        .unwrap_found();

    assert_eq!(user.state, WalletUserState::Active);

    // Resetting should be idempotent
    reset_wallet_user_state(&db, wallet_user_id).await.unwrap();

    let user = find_wallet_user_by_wallet_id(&db, &wallet_id)
        .await
        .unwrap()
        .unwrap_found();

    assert_eq!(user.state, WalletUserState::Active);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_store_recovery_code() {
    let db_setup = DbSetup::create().await;
    let (db, _, wallet_id, _) = common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;
    let (_, _, other_wallet_id, _) = common::create_test_user(&db_setup, WalletDeviceVendor::Google).await;

    // Each of the two users created above should start out with a recovery code that is null.
    let wallet_user = find_wallet_user_by_wallet_id(&db, &wallet_id).await.unwrap();
    let other_wallet_user = find_wallet_user_by_wallet_id(&db, &other_wallet_id).await.unwrap();

    assert_matches!(
        wallet_user, QueryResult::Found(wallet_user) if wallet_user.recovery_code.is_none()
    );
    assert_matches!(
        other_wallet_user, QueryResult::Found(wallet_user) if wallet_user.recovery_code.is_none()
    );

    let recovery_code: RecoveryCode = "cff292503cba8c4fbf2e5820dcdc468ae00f40c87b1af35513375800128fc00d"
        .to_owned()
        .into();
    // After updating the recovery_code for the first user it should be changed, while the other one should remain null
    store_recovery_code(&db, &other_wallet_id, recovery_code.clone())
        .await
        .expect("storing the recovery code should succeed");

    let wallet_user = find_wallet_user_by_wallet_id(&db, &wallet_id).await.unwrap();
    let other_wallet_user = find_wallet_user_by_wallet_id(&db, &other_wallet_id).await.unwrap();

    assert_matches!(
        wallet_user, QueryResult::Found(wallet_user) if wallet_user.recovery_code.is_none()
    );
    assert_matches!(
        other_wallet_user, QueryResult::Found(wallet_user) if wallet_user.recovery_code.as_ref().is_some_and(|rc| rc == &recovery_code)
    );

    // After updating the recovery_code for the second user it should be changed as well
    store_recovery_code(&db, &wallet_id, recovery_code.clone())
        .await
        .expect("storing the recovery code should succeed");

    let wallet_user = find_wallet_user_by_wallet_id(&db, &wallet_id).await.unwrap();
    let other_wallet_user = find_wallet_user_by_wallet_id(&db, &other_wallet_id).await.unwrap();

    assert_matches!(
        wallet_user, QueryResult::Found(wallet_user) if wallet_user.recovery_code.as_ref().is_some_and(|rc| rc == &recovery_code)
    );
    assert_matches!(
        other_wallet_user, QueryResult::Found(wallet_user) if wallet_user.recovery_code.as_ref().is_some_and(|rc| rc == &recovery_code)
    );

    // Updating the recovery_code for the first user again should give an error
    store_recovery_code(&db, &wallet_id, recovery_code.clone())
        .await
        .expect_err("storing the recovery code twice should error");
    store_recovery_code(&db, &other_wallet_id, recovery_code)
        .await
        .expect_err("storing the recovery code twice should error");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_has_multiple_accounts() {
    let db_setup = DbSetup::create().await;

    // Prepare three wallet users
    let (db, _, wallet_id1, _) = common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;
    let (_, wallet_user_id2, wallet_id2, _) = common::create_test_user(&db_setup, WalletDeviceVendor::Google).await;
    let (_, wallet_user_id3, wallet_id3, _) = common::create_test_user(&db_setup, WalletDeviceVendor::Apple).await;

    let recovery_code: RecoveryCode = random_string(64).into();

    // There is only one wallet user having the same recovery_code
    store_recovery_code(&db, &wallet_id1, recovery_code.clone())
        .await
        .expect("storing the recovery code should succeed");
    assert!(
        !has_multiple_active_accounts_by_recovery_code(&db, &recovery_code)
            .await
            .unwrap()
    );

    // There are two wallet users having the same recovery_code
    store_recovery_code(&db, &wallet_id2, recovery_code.clone())
        .await
        .expect("storing the recovery code should succeed");
    assert!(
        has_multiple_active_accounts_by_recovery_code(&db, &recovery_code)
            .await
            .unwrap()
    );

    // There are trhee wallet users having the same recovery_code
    store_recovery_code(&db, &wallet_id3, recovery_code.clone())
        .await
        .expect("storing the recovery code should succeed");
    assert!(
        has_multiple_active_accounts_by_recovery_code(&db, &recovery_code)
            .await
            .unwrap()
    );

    // After setting one of the wallet users to "Transferred", there are two wallet users having the same recovery_code
    transition_wallet_user_state(
        &db,
        wallet_user_id3,
        WalletUserState::Active,
        WalletUserState::Transferred,
    )
    .await
    .unwrap();
    assert!(
        has_multiple_active_accounts_by_recovery_code(&db, &recovery_code)
            .await
            .unwrap()
    );

    // After setting another of the wallet users to "Transferred", there is only one wallet user having the
    // recovery_code
    transition_wallet_user_state(
        &db,
        wallet_user_id2,
        WalletUserState::Active,
        WalletUserState::Transferred,
    )
    .await
    .unwrap();
    assert!(
        !has_multiple_active_accounts_by_recovery_code(&db, &recovery_code)
            .await
            .unwrap()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_revoke_wallet_users_counts_only_newly_revoked_wallets() {
    let db_setup = DbSetup::create().await;
    let db = db_from_setup(&db_setup).await;

    let mut wallet_user_ids = Vec::new();
    let mut wia_ids = HashSet::new();
    for _ in 0..3 {
        let wallet_user_id =
            create_wallet_user_with_random_keys(&db, WalletDeviceVendor::Apple, random_string(32).into()).await;
        let wia_id = Uuid::new_v4();
        wallet_user_wia::create(&db, wallet_user_id, wia_id).await.unwrap();
        wallet_user_ids.push(wallet_user_id);
        wia_ids.insert(wia_id);
    }

    let repositories = Repositories::from(db);
    let transaction = repositories.begin_transaction().await.unwrap();

    let already_revoked = repositories
        .revoke_wallet_users(
            &transaction,
            vec![wallet_user_ids[0]],
            RevocationReason::AdminRequest,
            Utc::now(),
        )
        .await
        .unwrap();
    assert_eq!(already_revoked.revoked_count, 1);

    let revoked = repositories
        .revoke_wallet_users(
            &transaction,
            wallet_user_ids,
            RevocationReason::AdminRequest,
            Utc::now(),
        )
        .await
        .unwrap();
    transaction.commit().await.unwrap();

    assert_eq!(revoked.revoked_count, 2);
    assert_eq!(revoked.wia_ids.into_iter().collect::<HashSet<_>>(), wia_ids);
}
