//! Database integration tests for the Admin Portal's task endpoints (`create`/`withdraw`/`review`/`list`).
//!
//! These exercise the real HTTP router (`admin_portal::router`) against a real, migrated Postgres database for
//! both the main schema and the audit log schema, wired up exactly like production (see `router_state.rs`). Only
//! the happy flow of each operation is covered here; the not-found/forbidden/invalid-state/conflict paths are
//! already covered by the HTTP-layer integration tests in `src/admin_portal.rs` and the
//! persistence-layer DB tests in `wallet_provider_persistence/tests/admin_task.rs`.
//! Although E2E browser tests also cover these flows, these tests provide shorter iteration times, but don't include
//! the frontend.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::body::to_bytes;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use chrono::Utc;
use serde::de::DeserializeOwned;
use serde_json::json;
use tower::ServiceExt;
use utils::vec_nonempty;
use uuid::Uuid;
use wallet_account::messages::errors::RevocationReason;
use wallet_provider::admin_portal;
use wallet_provider::admin_portal::CheckRecoveryCodeRequest;
use wallet_provider::admin_portal::CheckRecoveryCodeResponse;
use wallet_provider::admin_portal::CheckWalletRequest;
use wallet_provider::admin_portal::CheckWalletResponse;
use wallet_provider::admin_portal::CreateTaskRequest;
use wallet_provider::admin_portal::RecoveryCodeStatus;
use wallet_provider::admin_portal::ReviewTaskRequest;
use wallet_provider::admin_portal::SESSION_ID_COOKIE;
use wallet_provider::admin_portal::TaskResponse;
use wallet_provider::admin_portal::WithdrawTaskRequest;
use wallet_provider::test_support::TestState;
use wallet_provider::test_support::post_json_request_with_csrf;
use wallet_provider::test_support::setup_state;
use wallet_provider_domain::model::admin_portal_session::AdminPortalUserSession;
use wallet_provider_domain::model::admin_portal_session::CsrfToken;
use wallet_provider_domain::model::admin_task::BlockUserParameters;
use wallet_provider_domain::model::admin_task::CreateAdminTask;
use wallet_provider_domain::model::admin_task::ReviewAdminTask;
use wallet_provider_domain::model::admin_task::ReviewVerdict;
use wallet_provider_domain::model::admin_task::RevokeSolutionParameters;
use wallet_provider_domain::model::admin_task::RevokeWalletParameters;
use wallet_provider_domain::model::admin_task::TaskPayload;
use wallet_provider_domain::model::admin_task::TaskStatus;
use wallet_provider_domain::model::admin_task::UnblockUserParameters;
use wallet_provider_domain::model::admin_task::WithdrawAdminTask;
use wallet_provider_domain::model::wallet_flag::WalletFlag;
use wallet_provider_domain::model::wallet_user::RecoveryCode;
use wallet_provider_domain::model::wallet_user::WalletId;
use wallet_provider_domain::repository::AdminPortalRepository;
use wallet_provider_domain::repository::Committable;
use wallet_provider_domain::repository::TransactionStarter;
use wallet_provider_domain::repository::WalletFlagRepository;
use wallet_provider_domain::repository::WalletUserRepository;
use wallet_provider_persistence::repositories::Repositories;
use wallet_provider_persistence::test::WalletDeviceVendor;
use wallet_provider_persistence::test::create_wallet_user_with_random_keys;
use wallet_provider_service::admin_portal::Privilege;
use wallet_provider_service::admin_portal::wallet_lookup::WalletRevocationState;

/// An admin portal user. Every user gets a unique id, so tests sharing a database do not see each other's data.
struct TestUser {
    id: String,
    display_name: String,
}

impl TestUser {
    fn new(name: &str) -> Self {
        Self {
            id: format!("{name}-{}", Uuid::new_v4()),
            display_name: format!("{name} Display Name"),
        }
    }
}

async fn test_admin_portal_app() -> (Router, Repositories, TestState) {
    let setup = setup_state().await;
    (
        admin_portal::router(Arc::clone(&setup)),
        setup.repositories.clone(),
        setup,
    )
}

async fn seed_session(repositories: &Repositories, user: &TestUser, privileges: &[Privilege]) -> String {
    let roles = privileges.iter().map(|p| format!("privilege_{p}")).collect();
    let session_id = Uuid::new_v4().to_string();
    repositories
        .insert_user_session(
            session_id.clone(),
            AdminPortalUserSession {
                csrf_token: CsrfToken::generate(),
                user_id: user.id.clone(),
                display_name: user.display_name.clone(),
                roles,
                id_token: "the-id-token".to_string(),
                expires_at: Utc::now() + chrono::TimeDelta::minutes(5),
            },
        )
        .await
        .expect("should insert session");

    format!("{SESSION_ID_COOKIE}={session_id}")
}

/// Returns a recovery code that is unique within the test, so that tests do not share wallets.
fn new_recovery_code() -> String {
    format!("recovery-code-{}", Uuid::new_v4())
}

fn block_user_payload(recovery_codes: &[String]) -> TaskPayload {
    let recovery_codes = recovery_codes
        .iter()
        .map(|recovery_code| RecoveryCode::from(recovery_code.clone()))
        .collect::<Vec<_>>();

    TaskPayload::BlockUser(BlockUserParameters {
        recovery_codes: recovery_codes.try_into().unwrap(),
    })
}

fn unblock_user_payload(recovery_codes: &[String]) -> TaskPayload {
    let recovery_codes = recovery_codes
        .iter()
        .map(|recovery_code| RecoveryCode::from(recovery_code.clone()))
        .collect::<Vec<_>>();

    TaskPayload::UnblockUser(UnblockUserParameters {
        recovery_codes: recovery_codes.try_into().unwrap(),
    })
}

/// Denies `recovery_code`, as approving a block user task does.
async fn deny_recovery_code(repositories: &Repositories, recovery_code: &str) {
    let transaction = repositories.begin_transaction().await.unwrap();
    repositories
        .deny_recovery_codes(
            &transaction,
            &vec_nonempty![RecoveryCode::from(recovery_code.to_string())].into(),
        )
        .await
        .unwrap();
    transaction.commit().await.unwrap();
}

/// Inserts a wallet user with a unique wallet id and `recovery_code`, and returns that wallet id.
async fn seed_wallet_with_recovery_code(repositories: &Repositories, recovery_code: &str) -> WalletId {
    let wallet_id = seed_wallet(repositories).await;
    let transaction = repositories.begin_transaction().await.unwrap();
    repositories
        .store_recovery_code(&transaction, &wallet_id, RecoveryCode::from(recovery_code.to_string()))
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    wallet_id
}

/// Revokes the wallet with `wallet_id`, as an admin would.
async fn revoke_wallet(repositories: &Repositories, wallet_id: &WalletId) {
    let transaction = repositories.begin_transaction().await.unwrap();
    let wallet_user_ids = repositories
        .find_wallet_user_id_by_wallet_ids(&transaction, &HashSet::from([wallet_id.clone()]))
        .await
        .unwrap()
        .into_values()
        .collect();
    repositories
        .revoke_wallet_users(
            &transaction,
            wallet_user_ids,
            RevocationReason::AdminRequest,
            Utc::now(),
        )
        .await
        .unwrap();
    transaction.commit().await.unwrap();
}

fn revoke_wallet_payload() -> TaskPayload {
    TaskPayload::RevokeWallet(RevokeWalletParameters {
        wallet_ids: vec_nonempty!["wallet-1".to_string().into()].into(),
    })
}

/// Inserts a wallet user with a unique wallet id and returns that wallet id.
async fn seed_wallet(repositories: &Repositories) -> WalletId {
    let wallet_id = WalletId::from(format!("wallet-{}", Uuid::new_v4()));
    let transaction = repositories.begin_transaction().await.unwrap();
    create_wallet_user_with_random_keys(&transaction, WalletDeviceVendor::Apple, wallet_id.clone()).await;
    transaction.commit().await.unwrap();
    wallet_id
}

async fn seed_task(repositories: &Repositories, creator: &TestUser) -> Uuid {
    seed_task_with_payload(repositories, creator, revoke_wallet_payload()).await
}

async fn seed_task_with_payload(repositories: &Repositories, creator: &TestUser, payload: TaskPayload) -> Uuid {
    let task = repositories
        .insert_task(CreateAdminTask {
            id: Uuid::new_v4(),
            created_at: Utc::now(),
            created_by_user_id: creator.id.clone(),
            created_by_display_name: creator.display_name.clone(),
            payload,
            task_reason: "because reasons".to_string(),
        })
        .await
        .expect("should insert task");

    task.id
}

async fn json_body<T: DeserializeOwned>(response: axum::response::Response) -> T {
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&body).unwrap()
}

#[rstest::rstest]
#[case::withdraw(None, None)]
#[case::approve(Some(ReviewVerdict::Approve), Some(ReviewVerdict::Approve))]
#[case::reject(Some(ReviewVerdict::Reject), Some(ReviewVerdict::Reject))]
#[case::opposite_verdicts(Some(ReviewVerdict::Approve), Some(ReviewVerdict::Reject))]
#[case::withdraw_vs_approve(None, Some(ReviewVerdict::Approve))]
#[case::withdraw_vs_reject(None, Some(ReviewVerdict::Reject))]
#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_concurrent_task_mutations(
    #[case] first_verdict: Option<ReviewVerdict>,
    #[case] second_verdict: Option<ReviewVerdict>,
) {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let bob = TestUser::new("bob");
    let creator_cookie = seed_session(&repositories, &alice, &[Privilege::RevokeWallet]).await;
    let reviewer_cookie = seed_session(&repositories, &bob, &[Privilege::RevokeWallet]).await;
    let task_id = seed_task(&repositories, &alice).await;

    let creator_token = csrf_token(&app, &creator_cookie).await;
    let reviewer_token = csrf_token(&app, &reviewer_cookie).await;
    let request = |verdict: Option<ReviewVerdict>| match verdict {
        None => post_json_request_with_csrf(
            &format!("/tasks/{task_id}/withdraw"),
            &creator_cookie,
            &creator_token,
            &WithdrawTaskRequest {
                withdrawal_comment: "concurrent withdrawal".to_string(),
            },
        ),
        Some(verdict) => post_json_request_with_csrf(
            &format!("/tasks/{task_id}/review"),
            &reviewer_cookie,
            &reviewer_token,
            &ReviewTaskRequest {
                verdict,
                review_comment: "concurrent review".to_string(),
            },
        ),
    };

    // Both endpoints must wait for the same database row lock before checking its state.
    let transaction = repositories.begin_transaction().await.unwrap();
    repositories
        .find_task_by_id_for_update(&transaction, task_id)
        .await
        .unwrap()
        .unwrap();
    let first = app.clone().oneshot(request(first_verdict));
    let second = app.oneshot(request(second_verdict));
    tokio::pin!(first, second);
    assert!(
        tokio::time::timeout(Duration::from_millis(100), &mut first)
            .await
            .is_err()
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(100), &mut second)
            .await
            .is_err()
    );
    transaction.commit().await.unwrap();

    let (first, second) =
        tokio::time::timeout(Duration::from_secs(10), async { tokio::join!(&mut first, &mut second) })
            .await
            .expect("both requests should finish after the lock is released");
    let first = first.unwrap();
    let second = second.unwrap();
    if first_verdict == second_verdict {
        assert_eq!(first.status(), StatusCode::OK);
        assert_eq!(second.status(), StatusCode::OK);
        assert_eq!(
            json_body::<serde_json::Value>(first).await,
            json_body::<serde_json::Value>(second).await
        );
    } else {
        assert!(matches!(
            (first.status(), second.status()),
            (StatusCode::OK, StatusCode::CONFLICT) | (StatusCode::CONFLICT, StatusCode::OK)
        ));
    }
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_check_wallet_succeeds() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let cookie = seed_session(&repositories, &alice, &[Privilege::RevokeWallet]).await;
    let wallet_id = seed_wallet(&repositories).await;

    let token = csrf_token(&app, &cookie).await;

    let request = post_json_request_with_csrf("/wallets/check", &cookie, &token, &CheckWalletRequest { wallet_id });

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let body: CheckWalletResponse = json_body(response).await;
    assert_eq!(body.status, WalletRevocationState::Revokable);
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_check_wallet_bad_request() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let cookie = seed_session(&repositories, &alice, &[Privilege::RevokeWallet]).await;

    let token = csrf_token(&app, &cookie).await;

    let request = post_json_request_with_csrf("/wallets/check", &cookie, &token, &json!({ "walletId": 3 }));

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_check_recovery_code_counts_active_and_inactive_wallets() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let cookie = seed_session(&repositories, &alice, &[Privilege::BlockUser]).await;
    let recovery_code = new_recovery_code();
    seed_wallet_with_recovery_code(&repositories, &recovery_code).await;
    let revoked_wallet = seed_wallet_with_recovery_code(&repositories, &recovery_code).await;
    revoke_wallet(&repositories, &revoked_wallet).await;

    let token = csrf_token(&app, &cookie).await;

    let request = post_json_request_with_csrf(
        "/recovery-codes/check",
        &cookie,
        &token,
        &CheckRecoveryCodeRequest {
            recovery_code: RecoveryCode::from(recovery_code),
        },
    );

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let body: CheckRecoveryCodeResponse = json_body(response).await;
    assert_eq!(body.status(), RecoveryCodeStatus::Allowed);
    assert_eq!(body.active_wallet_count(), 1);
    assert_eq!(body.inactive_wallet_count(), 1);
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_check_recovery_code_unknown_returns_unknown_status() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let cookie = seed_session(&repositories, &alice, &[Privilege::BlockUser]).await;

    let token = csrf_token(&app, &cookie).await;

    let request = post_json_request_with_csrf(
        "/recovery-codes/check",
        &cookie,
        &token,
        &CheckRecoveryCodeRequest {
            recovery_code: RecoveryCode::from(new_recovery_code()),
        },
    );

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let body: CheckRecoveryCodeResponse = json_body(response).await;
    assert_eq!(body.status(), RecoveryCodeStatus::NotKnown);
    assert_eq!(body.active_wallet_count(), 0);
    assert_eq!(body.inactive_wallet_count(), 0);
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_create_block_user_task_accepts_unknown_recovery_code() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let cookie = seed_session(&repositories, &alice, &[Privilege::BlockUser]).await;
    let token = csrf_token(&app, &cookie).await;
    // No wallet has this recovery code, which is allowed: a wallet may not have been created yet.
    let payload = block_user_payload(&[new_recovery_code()]);

    let response = app
        .oneshot(create_task_request(&cookie, &token, payload.clone()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    let task: TaskResponse = json_body(response).await;
    assert_eq!(task.status, TaskStatus::Created);
    assert_eq!(task.payload, payload);
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_block_user_task_approval_revokes_wallet() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let bob = TestUser::new("bob");
    let cookie = seed_session(&repositories, &bob, &[Privilege::BlockUser]).await;
    let token = csrf_token(&app, &cookie).await;

    let recovery_code = new_recovery_code();
    seed_wallet_with_recovery_code(&repositories, &recovery_code).await;
    let task_id = seed_task_with_payload(
        &repositories,
        &alice,
        block_user_payload(std::slice::from_ref(&recovery_code)),
    )
    .await;

    let response = app
        .clone()
        .oneshot(review_request(task_id, &cookie, &token, ReviewVerdict::Approve))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let task: TaskResponse = json_body(response).await;
    assert_eq!(task.status, TaskStatus::Approved);
    assert_eq!(task.execution_successful, Some(true));
    assert_eq!(task.execution_details, Some("revoked 1 wallet(s)".to_string()));

    // The wallet is now revoked, so the recovery code has no active wallets left.
    let request = post_json_request_with_csrf(
        "/recovery-codes/check",
        &cookie,
        &token,
        &CheckRecoveryCodeRequest {
            recovery_code: RecoveryCode::from(recovery_code),
        },
    );
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let body: CheckRecoveryCodeResponse = json_body(response).await;
    assert_eq!(body.status(), RecoveryCodeStatus::Denied);
    assert_eq!(body.active_wallet_count(), 0);
    assert_eq!(body.inactive_wallet_count(), 1);
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_create_unblock_user_task_accepts_denied_recovery_code() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let cookie = seed_session(&repositories, &alice, &[Privilege::UnblockUser]).await;
    let token = csrf_token(&app, &cookie).await;
    let recovery_code = new_recovery_code();
    deny_recovery_code(&repositories, &recovery_code).await;
    let payload = unblock_user_payload(std::slice::from_ref(&recovery_code));

    let request = post_json_request_with_csrf(
        "/tasks",
        &cookie,
        &token,
        &CreateTaskRequest {
            payload: payload.clone(),
            task_reason: "integration test".to_string(),
        },
    );

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    let task: TaskResponse = json_body(response).await;
    assert_eq!(task.status, TaskStatus::Created);
    assert_eq!(task.payload, payload);
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_unblock_user_task_approval_allows_recovery_code() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let bob = TestUser::new("bob");
    let cookie = seed_session(&repositories, &bob, &[Privilege::UnblockUser]).await;
    let token = csrf_token(&app, &cookie).await;
    let recovery_code = new_recovery_code();
    deny_recovery_code(&repositories, &recovery_code).await;
    let task_id = seed_task_with_payload(
        &repositories,
        &alice,
        unblock_user_payload(std::slice::from_ref(&recovery_code)),
    )
    .await;

    let response = app
        .oneshot(review_request(task_id, &cookie, &token, ReviewVerdict::Approve))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let task: TaskResponse = json_body(response).await;
    assert_eq!(task.status, TaskStatus::Approved);
    assert_eq!(task.execution_successful, Some(true));
    assert_eq!(
        task.execution_details,
        Some("unblocked 1 recovery code(s) excluding those that were already allowed".to_string())
    );

    let transaction = repositories.begin_transaction().await.unwrap();
    let is_denied = repositories
        .find_recovery_code_is_denied(&transaction, &RecoveryCode::from(recovery_code))
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    assert!(!is_denied);
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_revoke_solution_task_creation_and_approval() {
    let (app, repositories, _state) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let bob = TestUser::new("bob");
    let creator_cookie = seed_session(&repositories, &alice, &[Privilege::RevokeSolution]).await;
    let reviewer_cookie = seed_session(&repositories, &bob, &[Privilege::RevokeSolution]).await;

    let creator_token = csrf_token(&app, &creator_cookie).await;
    let request = post_json_request_with_csrf(
        "/tasks",
        &creator_cookie,
        &creator_token,
        &json!({"taskType": "revoke_solution", "taskParameters": {}, "taskReason": "integration test"}),
    );
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let created: TaskResponse = json_body(response).await;
    assert_eq!(
        created.payload,
        TaskPayload::RevokeSolution(RevokeSolutionParameters {})
    );
    assert_eq!(created.status, TaskStatus::Created);
    assert!(!repositories.get_flag(WalletFlag::SolutionRevoked).await.unwrap());

    let reviewer_token = csrf_token(&app, &reviewer_cookie).await;
    let response = app
        .oneshot(review_request(
            created.task_id,
            &reviewer_cookie,
            &reviewer_token,
            ReviewVerdict::Approve,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let approved: TaskResponse = json_body(response).await;
    assert_eq!(
        approved.payload,
        TaskPayload::RevokeSolution(RevokeSolutionParameters {})
    );
    assert_eq!(approved.status, TaskStatus::Approved);
    assert!(approved.executed_at.is_some());
    assert_eq!(approved.execution_successful, Some(true));
    assert_eq!(approved.execution_details.as_deref(), Some("revoked solution"));
    assert!(repositories.get_flag(WalletFlag::SolutionRevoked).await.unwrap());

    let stored = repositories.find_task_by_id(created.task_id).await.unwrap().unwrap();
    assert_eq!(stored.executed_at, approved.executed_at);
    assert_eq!(stored.execution_successful, approved.execution_successful);
    assert_eq!(stored.execution_details, approved.execution_details);
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_create_task_succeeds() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let cookie = seed_session(&repositories, &alice, &[Privilege::RevokeWallet]).await;
    let token = csrf_token(&app, &cookie).await;
    let wallet_id = seed_wallet(&repositories).await;
    let payload = TaskPayload::RevokeWallet(RevokeWalletParameters {
        wallet_ids: vec_nonempty![wallet_id].into(),
    });

    let response = app
        .oneshot(create_task_request(&cookie, &token, payload.clone()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    let task: TaskResponse = json_body(response).await;
    assert_eq!(task.status, TaskStatus::Created);
    assert_eq!(task.payload, payload);
    assert_eq!(task.created_by, alice.display_name);
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_withdraw_task_succeeds() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let cookie = seed_session(&repositories, &alice, &[Privilege::RevokeWallet]).await;
    let token = csrf_token(&app, &cookie).await;
    let task_id = seed_task(&repositories, &alice).await;

    let request = post_json_request_with_csrf(
        &format!("/tasks/{task_id}/withdraw"),
        &cookie,
        &token,
        &WithdrawTaskRequest {
            withdrawal_comment: "no longer needed".to_string(),
        },
    );

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let task: TaskResponse = json_body(response).await;
    assert_eq!(task.task_id, task_id);
    assert_eq!(task.status, TaskStatus::Withdrawn);
    assert_eq!(task.withdrawal_comment, Some("no longer needed".to_string()));
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_review_task_approve_succeeds() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let bob = TestUser::new("bob");
    let cookie = seed_session(&repositories, &bob, &[Privilege::RevokeWallet]).await;
    let token = csrf_token(&app, &cookie).await;
    let wallet_id = seed_wallet(&repositories).await;
    let payload = TaskPayload::RevokeWallet(RevokeWalletParameters {
        wallet_ids: vec_nonempty![wallet_id].into(),
    });
    let task_id = seed_task_with_payload(&repositories, &alice, payload).await;

    let response = app
        .oneshot(review_request(task_id, &cookie, &token, ReviewVerdict::Approve))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let task: TaskResponse = json_body(response).await;
    assert_eq!(task.task_id, task_id);
    assert_eq!(task.status, TaskStatus::Approved);
    assert_eq!(task.reviewed_by, Some(bob.display_name));
    assert_eq!(task.review_comment, Some("looks good".to_string()));
    assert!(task.executed_at.is_some());
    assert_eq!(task.execution_successful, Some(true));
    assert_eq!(task.execution_details, Some("revoked 1 wallet(s)".to_string()));
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_review_task_approve_stores_failed_execution_for_unknown_wallet() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let bob = TestUser::new("bob");
    let cookie = seed_session(&repositories, &bob, &[Privilege::RevokeWallet]).await;
    let token = csrf_token(&app, &cookie).await;
    let task_id = seed_task(&repositories, &alice).await;

    let response = app
        .oneshot(review_request(task_id, &cookie, &token, ReviewVerdict::Approve))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let task: TaskResponse = json_body(response).await;
    assert_eq!(task.status, TaskStatus::Approved);
    assert!(task.executed_at.is_some());
    assert_eq!(task.execution_successful, Some(false));
    assert!(task.execution_details.unwrap().contains("wallet ID not found"));
}

fn create_task_request(cookie: &str, token: &str, payload: TaskPayload) -> Request<Body> {
    post_json_request_with_csrf(
        "/tasks",
        cookie,
        token,
        &CreateTaskRequest {
            payload,
            task_reason: "integration test".to_string(),
        },
    )
}

fn review_request(task_id: Uuid, cookie: &str, token: &str, verdict: ReviewVerdict) -> Request<Body> {
    let review_comment = match verdict {
        ReviewVerdict::Approve => "looks good",
        ReviewVerdict::Reject => "not today",
    };
    post_json_request_with_csrf(
        &format!("/tasks/{task_id}/review"),
        cookie,
        token,
        &ReviewTaskRequest {
            verdict,
            review_comment: review_comment.to_string(),
        },
    )
}

#[rstest::rstest]
#[case::creator(true, false, &[], false, StatusCode::OK)]
#[case::reviewer(false, true, &[], false, StatusCode::OK)]
#[case::task_privilege(false, false, &[Privilege::RevokeWallet], false, StatusCode::OK)]
#[case::show_all_tasks(false, false, &[Privilege::ShowAllTasks], false, StatusCode::OK)]
#[case::unrelated_privilege(false, false, &[Privilege::BlockUser], false, StatusCode::FORBIDDEN)]
#[case::missing_task(false, false, &[Privilege::ShowAllTasks], true, StatusCode::NOT_FOUND)]
#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_retrieve_task(
    #[case] is_creator: bool,
    #[case] is_reviewer: bool,
    #[case] privileges: &[Privilege],
    #[case] missing_task: bool,
    #[case] expected_status: StatusCode,
) {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let creator = TestUser::new("creator");
    let reviewer = TestUser::new("reviewer");
    let other = TestUser::new("other");
    let user = if is_creator {
        &creator
    } else if is_reviewer {
        &reviewer
    } else {
        &other
    };
    let cookie = seed_session(&repositories, user, privileges).await;
    let task_id = seed_task(&repositories, &creator).await;
    let transaction = repositories.begin_transaction().await.unwrap();
    repositories
        .review_task(
            &transaction,
            ReviewAdminTask {
                task_id,
                reviewed_at: Utc::now(),
                reviewed_by_user_id: reviewer.id.clone(),
                reviewed_by_display_name: reviewer.display_name.clone(),
                review_comment: "not today".to_string(),
                review_verdict: ReviewVerdict::Reject,
            },
        )
        .await
        .unwrap()
        .expect("task should be reviewed");
    transaction.commit().await.unwrap();

    let requested_id = if missing_task { Uuid::new_v4() } else { task_id };
    let request = Request::builder()
        .method("GET")
        .uri(format!("/tasks/{requested_id}"))
        .header(header::COOKIE, cookie)
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), expected_status);

    if expected_status == StatusCode::OK {
        let task: TaskResponse = json_body(response).await;
        assert_eq!(task.task_id, task_id);
        assert_eq!(task.created_by, creator.display_name);
        assert_eq!(task.payload, revoke_wallet_payload());
        assert_eq!(task.task_reason, "because reasons");
        assert_eq!(task.status, TaskStatus::Rejected);
        assert_eq!(task.reviewed_by, Some(reviewer.display_name));
        assert_eq!(task.review_comment.as_deref(), Some("not today"));
        assert_eq!(task.is_own_task, is_creator);
    }
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_list_tasks_open_succeeds() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let cookie = seed_session(&repositories, &alice, &[Privilege::RevokeWallet]).await;
    let task_id = seed_task(&repositories, &alice).await;

    let request = Request::builder()
        .method("GET")
        .uri("/tasks?view=open")
        .header(header::COOKIE, cookie)
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let tasks: Vec<TaskResponse> = json_body(response).await;
    assert!(tasks.iter().any(|task| task.task_id == task_id));
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_list_tasks_history_succeeds() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let cookie = seed_session(&repositories, &alice, &[Privilege::RevokeWallet]).await;
    let task_id = seed_task(&repositories, &alice).await;
    let transaction = repositories.begin_transaction().await.unwrap();
    repositories
        .withdraw_task(
            &transaction,
            WithdrawAdminTask {
                task_id,
                withdrawal_comment: "no longer needed".to_string(),
                withdrawn_at: Utc::now(),
            },
        )
        .await
        .expect("should execute withdrawal")
        .expect("task should be withdrawn");
    transaction.commit().await.unwrap();

    let request = Request::builder()
        .method("GET")
        .uri("/tasks?view=history")
        .header(header::COOKIE, cookie)
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let tasks: Vec<TaskResponse> = json_body(response).await;
    assert!(tasks.iter().any(|task| task.task_id == task_id));
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_list_tasks_reviewable_succeeds() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let bob = TestUser::new("bob");
    let cookie = seed_session(&repositories, &bob, &[Privilege::RevokeWallet]).await;
    let task_id = seed_task(&repositories, &alice).await;

    let request = Request::builder()
        .method("GET")
        .uri("/tasks?view=reviewable")
        .header(header::COOKIE, cookie)
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let tasks: Vec<TaskResponse> = json_body(response).await;
    assert!(tasks.iter().any(|task| task.task_id == task_id));
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_list_tasks_all_open_succeeds() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let bob = TestUser::new("bob");
    let cookie = seed_session(&repositories, &bob, &[Privilege::ShowAllTasks]).await;
    let task_id = seed_task(&repositories, &alice).await;

    let request = Request::builder()
        .method("GET")
        .uri("/tasks?view=all_open")
        .header(header::COOKIE, cookie)
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let tasks: Vec<TaskResponse> = json_body(response).await;
    assert!(tasks.iter().any(|task| task.task_id == task_id));
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_list_tasks_all_completed_succeeds() {
    let (app, repositories, _db_setup) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let bob = TestUser::new("bob");
    let cookie = seed_session(&repositories, &bob, &[Privilege::ShowAllTasks]).await;
    let task_id = seed_task(&repositories, &alice).await;
    let transaction = repositories.begin_transaction().await.unwrap();
    repositories
        .withdraw_task(
            &transaction,
            WithdrawAdminTask {
                task_id,
                withdrawal_comment: "no longer needed".to_string(),
                withdrawn_at: Utc::now(),
            },
        )
        .await
        .expect("should execute withdrawal")
        .expect("task should be withdrawn");
    transaction.commit().await.unwrap();

    let request = Request::builder()
        .method("GET")
        .uri("/tasks?view=all_completed")
        .header(header::COOKIE, cookie)
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let tasks: Vec<TaskResponse> = json_body(response).await;
    assert!(tasks.iter().any(|task| task.task_id == task_id));
}

async fn csrf_token(app: &Router, cookie: &str) -> String {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/csrf-token")
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert!(!response.headers().contains_key(header::SET_COOKIE));
    let body: serde_json::Value = json_body(response).await;
    body["csrfToken"].as_str().unwrap().to_owned()
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn csrf_token_requires_authentication() {
    let (app, _, _state) = test_admin_portal_app().await;
    let response = app
        .oneshot(Request::builder().uri("/api/csrf-token").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[serial_test::serial(hsm)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn csrf_token_is_stable_and_unique_per_login_session() {
    let (app, repositories, _state) = test_admin_portal_app().await;
    let alice = TestUser::new("alice");
    let first_session_id = seed_session(&repositories, &alice, &[Privilege::RevokeWallet]).await;
    let second_session_id = seed_session(&repositories, &alice, &[Privilege::RevokeWallet]).await;
    let token = csrf_token(&app, &first_session_id).await;
    assert_ne!(token, first_session_id);
    assert_eq!(token, csrf_token(&app, &first_session_id).await);
    assert_ne!(token, csrf_token(&app, &second_session_id).await);
}
