use std::collections::HashSet;
use std::error::Error;
use std::iter;

use audit_log::audited;
use audit_log::model::AuditLog;
use audit_log::model::FromAuditLogError;
use chrono::DateTime;
use chrono::Utc;
use crypto::keys::SecureEcdsaKey;
use crypto::kid::Kid;
use futures::future;
use hsm::model::Hsm;
use hsm::model::encrypted::SivEncrypted;
use hsm::service::HsmError;
use itertools::Itertools;
use token_status_list::status_list_service::StatusListService;
use utils::generator::Generator;
use utils::vec_at_least::VecNonEmptyUnique;
use utils::vec_nonempty;
use wallet_account::RevocationCode;
use wallet_account::messages::errors::RevocationReason;
use wallet_provider_domain::keys::KidPair;
use wallet_provider_domain::model::QueryResult;
use wallet_provider_domain::model::wallet_flag::WalletFlag;
use wallet_provider_domain::model::wallet_user::RecoveryCode;
use wallet_provider_domain::model::wallet_user::WalletId;
use wallet_provider_domain::model::wallet_user::WalletUserIsRevoked;
use wallet_provider_domain::model::wallet_user::WalletUserState;
use wallet_provider_domain::model::wallet_user::WithKid;
use wallet_provider_domain::repository::Committable;
use wallet_provider_domain::repository::PersistenceError;
use wallet_provider_domain::repository::TransactionStarter;
use wallet_provider_domain::repository::WalletFlagRepository;
use wallet_provider_domain::repository::WalletUserRepository;

use crate::account_server::UserState;
use crate::flags::WalletFlags;
use crate::keys::revocation_code_key_identifiers;

#[derive(Debug, thiserror::Error)]
pub enum RevocationError {
    #[error("persistence error: {0}")]
    Storage(#[from] PersistenceError),

    #[error("flag error: {0}")]
    Flag(#[source] Box<dyn Error + Send + Sync>),

    #[error("error revoking WIA: {0}")]
    WiaRevocation(#[source] Box<dyn Error + Send + Sync>),

    #[error("wallet ID not found: {0:?}")]
    WalletIdsNotFound(HashSet<WalletId>),

    #[error("error encrypting revocation code: {0}")]
    RevocationCodeEncryption(#[source] HsmError),

    #[error("revocation code not found: {0}")]
    RevocationCodeNotFound(String),

    #[error("recovery code not found: {0}")]
    RecoveryCodeNotFound(RecoveryCode),

    #[error("error while auditing: {0}")]
    AuditLog(#[source] Box<dyn Error + Send + Sync>),
}

impl FromAuditLogError for RevocationError {
    fn from_audit_log_error(audit_log_error: Box<dyn Error + Send + Sync>) -> Self {
        Self::AuditLog(audit_log_error)
    }
}

/// Encrypts a revocation code under the keys identified by `kid`. The encryption is deterministic, so that a
/// wallet user can be looked up by the resulting ciphertext.
pub async fn encrypt_revocation_code<H>(
    hsm: &H,
    kid: &Kid,
    revocation_code: &RevocationCode,
) -> Result<WithKid<SivEncrypted<RevocationCode>>, HsmError>
where
    H: Hsm<Error = HsmError>,
{
    let value = hsm
        .encrypt_siv(
            &revocation_code_key_identifiers(kid),
            Vec::from(revocation_code.as_ref()),
        )
        .await?;

    Ok(WithKid {
        value,
        kid: kid.clone(),
    })
}

#[audited]
pub async fn revoke_wallet_by_revocation_code<T, R, F, H>(
    #[audit] revocation_code: RevocationCode,
    revocation_code_kids: &KidPair,
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
    time: &impl Generator<DateTime<Utc>>,
    #[auditor] audit_log: &impl AuditLog,
) -> Result<DateTime<Utc>, RevocationError>
where
    T: Committable,
    R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
    H: Hsm<Error = HsmError>,
{
    let revocation_reason = RevocationReason::UserRequest;

    // During a key rollover the revocation code may still be stored under the previous key, so look for it
    // under either of the two.
    let kids = iter::once(&revocation_code_kids.current).chain(&revocation_code_kids.previous);
    let encrypted_revocation_codes = future::try_join_all(
        kids.map(|kid| encrypt_revocation_code(&user_state.wallet_user_hsm, kid, &revocation_code)),
    )
    .await
    .map_err(RevocationError::RevocationCodeEncryption)?;

    let tx = user_state.repositories.begin_transaction().await?;

    let wallet_user_result = user_state
        .repositories
        .find_wallet_user_by_revocation_code(&tx, &encrypted_revocation_codes)
        .await?;

    let QueryResult::Found(wallet_user) = wallet_user_result else {
        return Err(RevocationError::RevocationCodeNotFound(revocation_code.into()));
    };

    // Idempotency: if the wallet is already revoked, use the existing revocation datetime.
    let revocation_date_time = if wallet_user.state == WalletUserState::Revoked {
        wallet_user
            .revocation_registration
            .expect("revoked wallet user must have a revocation_registration")
            .date_time
    } else {
        time.generate()
    };

    let revoked = user_state
        .repositories
        .revoke_wallet_users(&tx, vec![wallet_user.id], revocation_reason, revocation_date_time)
        .await?;

    // Commit transaction before updating status list
    tx.commit().await?;

    user_state
        .wia_status_list
        .revoke_attestation_batches(revoked.wia_ids)
        .await
        .map_err(|error| RevocationError::WiaRevocation(Box::new(error)))?;

    Ok(revocation_date_time)
}

#[audited]
pub async fn revoke_wallets_by_recovery_code<T, R, F, H>(
    #[audit] recovery_code: &RecoveryCode,
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
    time: &impl Generator<DateTime<Utc>>,
    #[auditor] audit_log: &impl AuditLog,
) -> Result<u64, RevocationError>
where
    T: Committable,
    R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
{
    system_revoke_wallets_by_recovery_code(recovery_code, user_state, time).await
}

pub(crate) async fn system_revoke_wallets_by_recovery_code<T, R, F, H>(
    recovery_code: &RecoveryCode,
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
    time: &impl Generator<DateTime<Utc>>,
) -> Result<u64, RevocationError>
where
    T: Committable,
    R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
{
    system_revoke_wallets_by_recovery_code_list(&vec_nonempty![recovery_code.clone()].into(), user_state, time).await
}

/// Denies all `recovery_codes` and revokes the wallets that have them, in one transaction, then revokes their WIAs in
/// the status list with a single call. Fails without revoking anything if the database fails. Returns the number of
/// wallets found per recovery code, including those that were already revoked, or 0 for codes that have no wallets.
pub async fn system_revoke_wallets_by_recovery_code_list<T, R, F, H>(
    recovery_codes: &VecNonEmptyUnique<RecoveryCode>,
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
    time: &impl Generator<DateTime<Utc>>,
) -> Result<u64, RevocationError>
where
    T: Committable,
    R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
{
    let revocation_reason = RevocationReason::AdminRequest;
    let revocation_date_time = time.generate();

    let tx = user_state.repositories.begin_transaction().await?;

    user_state.repositories.deny_recovery_codes(&tx, recovery_codes).await?;

    let wallet_user_ids = user_state
        .repositories
        .find_wallet_user_ids_by_recovery_codes(&tx, recovery_codes)
        .await?;

    let revoked = user_state
        .repositories
        .revoke_wallet_users(&tx, wallet_user_ids, revocation_reason, revocation_date_time)
        .await?;

    // Commit transaction before updating status list
    tx.commit().await?;

    user_state
        .wia_status_list
        .revoke_attestation_batches(revoked.wia_ids)
        .await
        .map_err(|error| RevocationError::WiaRevocation(Box::new(error)))?;

    Ok(revoked.revoked_count)
}

// TODO(PVW-6179) Remove once the admin-portal is complete.
#[audited]
pub async fn revoke_wallets_by_wallet_id<T, R, F, H>(
    #[audit] wallet_ids: &HashSet<WalletId>,
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
    time: &impl Generator<DateTime<Utc>>,
    #[auditor] audit_log: &impl AuditLog,
) -> Result<(), RevocationError>
where
    T: Committable,
    R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
{
    system_revoke_wallets_by_wallet_id(wallet_ids, user_state, time).await?;

    Ok(())
}

/// Revokes the wallets with the given IDs and commits the transaction, then revokes their WIAs in the status list.
/// Fails with [`RevocationError::WalletIdsNotFound`] without revoking anything if any of the wallet IDs do not exist.
/// Returns the number of wallets revoked by this call, excluding those that were already revoked.
pub(crate) async fn system_revoke_wallets_by_wallet_id<T, R, F, H>(
    wallet_ids: &HashSet<WalletId>,
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
    time: &impl Generator<DateTime<Utc>>,
) -> Result<u64, RevocationError>
where
    T: Committable,
    R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
{
    let tx = user_state.repositories.begin_transaction().await?;

    let found_wallets = user_state
        .repositories
        .find_wallet_user_id_by_wallet_ids(&tx, wallet_ids)
        .await?;

    if found_wallets.len() != wallet_ids.len() {
        let not_found_ids: HashSet<WalletId> = wallet_ids
            .difference(&found_wallets.into_keys().collect())
            .cloned()
            .collect();
        return Err(RevocationError::WalletIdsNotFound(not_found_ids));
    }

    let revoked = user_state
        .repositories
        .revoke_wallet_users(
            &tx,
            found_wallets.into_values().collect_vec(),
            RevocationReason::AdminRequest,
            time.generate(),
        )
        .await?;

    // Commit transaction before updating status list
    tx.commit().await?;

    // Revoke WIA attestations of all revoked wallets
    user_state
        .wia_status_list
        .revoke_attestation_batches(revoked.wia_ids)
        .await
        .map_err(|error| RevocationError::WiaRevocation(Box::new(error)))?;

    Ok(revoked.revoked_count)
}

#[audited]
pub async fn revoke_solution<R, F, H>(
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
    #[auditor] audit_log: &impl AuditLog,
) -> Result<(), RevocationError>
where
    F: WalletFlags,
{
    system_revoke_solution(user_state).await
}

pub(crate) async fn system_revoke_solution<R, F, H>(
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
) -> Result<(), RevocationError>
where
    F: WalletFlags,
{
    user_state
        .flags
        .set_solution_revoked()
        .await
        .map_err(|err| RevocationError::Flag(Box::new(err)))?;
    user_state
        .wia_status_list
        .republish_all(false)
        .await
        .map_err(|error| RevocationError::WiaRevocation(Box::new(error)))?;
    Ok(())
}

pub async fn restore_solution<R, F, H>(
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
) -> Result<(), RevocationError>
where
    R: WalletFlagRepository,
{
    user_state
        .repositories
        .clear_flag(WalletFlag::SolutionRevoked)
        .await
        .map_err(|err| RevocationError::Flag(Box::new(err)))?;
    user_state
        .wia_status_list
        .republish_all(true)
        .await
        .map_err(|error| RevocationError::WiaRevocation(Box::new(error)))?;
    Ok(())
}

pub async fn list_wallets<T, R, F, H>(
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
) -> Result<Vec<WalletUserIsRevoked>, RevocationError>
where
    T: Committable,
    R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
{
    let tx = user_state.repositories.begin_transaction().await?;
    let wallet_ids = user_state.repositories.list_wallets(&tx).await?;

    tx.commit().await?;

    Ok(wallet_ids)
}

pub async fn list_denied_recovery_codes<T, R, F, H>(
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
) -> Result<Vec<RecoveryCode>, RevocationError>
where
    T: Committable,
    R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
{
    let tx = user_state.repositories.begin_transaction().await?;
    let wallet_ids = user_state.repositories.list_denied_recovery_codes(&tx).await?;

    tx.commit().await?;

    Ok(wallet_ids)
}

pub async fn remove_denied_recovery_code<T, R, F, H>(
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
    recovery_code: &RecoveryCode,
) -> Result<(), RevocationError>
where
    T: Committable,
    R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
{
    let tx = user_state.repositories.begin_transaction().await?;
    let removed = user_state
        .repositories
        .allow_recovery_codes(&tx, &vec_nonempty![recovery_code.clone()].into())
        .await?;

    tx.commit().await?;

    if removed != 1 {
        return Err(RevocationError::RecoveryCodeNotFound(recovery_code.to_owned()));
    }

    Ok(())
}

pub async fn remove_denied_recovery_codes<T, R, F, H>(
    user_state: &UserState<R, F, H, impl SecureEcdsaKey, impl StatusListService>,
    recovery_codes: &VecNonEmptyUnique<RecoveryCode>,
) -> Result<u64, RevocationError>
where
    T: Committable,
    R: TransactionStarter<TransactionType = T> + WalletUserRepository<TransactionType = T>,
{
    let tx = user_state.repositories.begin_transaction().await?;
    let unblocked = user_state
        .repositories
        .allow_recovery_codes(&tx, recovery_codes)
        .await?;

    tx.commit().await?;

    Ok(unblocked)
}
