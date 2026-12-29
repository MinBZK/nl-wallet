use std::collections::HashMap;

use apple_app_attest::AssertionCounter;
use chrono::DateTime;
use chrono::Utc;
use crypto::kid::Kid;
use hsm::model::encrypted::Encrypted;
use hsm::model::encrypted::InitializationVector;
use hsm::model::encrypted::SivEncrypted;
use p256::ecdsa::VerifyingKey;
use p256::pkcs8::DecodePublicKey;
use p256::pkcs8::EncodePublicKey;
use sea_orm::ActiveModelTrait;
use sea_orm::Condition;
use sea_orm::ConnectionTrait;
use sea_orm::EntityTrait;
use sea_orm::ExprTrait;
use sea_orm::FromQueryResult;
use sea_orm::JoinType;
use sea_orm::PaginatorTrait;
use sea_orm::QueryFilter;
use sea_orm::QuerySelect;
use sea_orm::RelationTrait;
use sea_orm::Set;
use sea_orm::prelude::DateTimeWithTimeZone;
use sea_orm::prelude::Expr;
use sea_orm::sea_query::IntoCondition;
use sea_orm::sea_query::IntoIden;
use sea_orm::sea_query::OnConflict;
use sea_orm::sea_query::Query;
use sea_orm::sea_query::SelectStatement;
use sea_orm::sea_query::SimpleExpr;
use utils::vec_at_least::VecNonEmptyUnique;
use uuid::Uuid;
use wallet_account::RevocationCode;
use wallet_account::messages::errors::RevocationReason;
use wallet_provider_domain::model::QueryResult;
use wallet_provider_domain::model::wallet_user::AndroidHardwareIdentifiers;
use wallet_provider_domain::model::wallet_user::InstructionChallenge;
use wallet_provider_domain::model::wallet_user::RecoveryCode;
use wallet_provider_domain::model::wallet_user::RevocationRegistration;
use wallet_provider_domain::model::wallet_user::WalletId;
use wallet_provider_domain::model::wallet_user::WalletUser;
use wallet_provider_domain::model::wallet_user::WalletUserAttestation;
use wallet_provider_domain::model::wallet_user::WalletUserAttestationCreate;
use wallet_provider_domain::model::wallet_user::WalletUserCreate;
use wallet_provider_domain::model::wallet_user::WalletUserIsRevoked;
use wallet_provider_domain::model::wallet_user::WalletUserQueryResult;
use wallet_provider_domain::model::wallet_user::WalletUserState;
use wallet_provider_domain::model::wallet_user::WalletUserStateQueryResult;
use wallet_provider_domain::model::wallet_user::WithKid;
use wallet_provider_domain::repository::PersistenceError;

use crate::PersistenceConnection;
use crate::entity::recovery_code;
use crate::entity::wallet_user;
use crate::entity::wallet_user_android_attestation;
use crate::entity::wallet_user_apple_attestation;
use crate::entity::wallet_user_instruction_challenge;

type Result<T> = std::result::Result<T, PersistenceError>;

fn recovery_code_is_denied_statement() -> SelectStatement {
    Query::select()
        .column(recovery_code::Column::IsDenied)
        .from(recovery_code::Entity)
        .and_where(
            Expr::col((recovery_code::Entity, recovery_code::COLUMN.recovery_code))
                .eq(Expr::col((wallet_user::Entity, wallet_user::COLUMN.recovery_code))),
        )
        .and_where(Expr::col((recovery_code::Entity, recovery_code::COLUMN.is_denied)).eq(true))
        .take()
}

#[derive(FromQueryResult)]
#[sea_orm(entity = "wallet_user::Entity")]
pub struct WalletUserStateModel {
    pub wallet_id: String,
    pub state: String,
    pub revocation_reason: Option<String>,
    pub revocation_date_time: Option<DateTimeWithTimeZone>,
    pub recovery_code: Option<String>,
    pub recovery_code_is_denied: bool,
}

fn parse_revocation_registration(
    reason: Option<String>,
    date_time: Option<DateTimeWithTimeZone>,
) -> Option<RevocationRegistration> {
    match (reason, date_time) {
        (Some(reason), Some(date_time)) => Some(RevocationRegistration {
            reason: reason.parse().unwrap(),
            date_time: date_time.into(),
        }),
        (None, None) => None,
        _ => panic!("every reason should have a registered datetime"),
    }
}

// Note: this function is not optimized for production use, as it loads all wallets at once and does not implement
// pagination. It is only intended for demo, test and debugging purposes.
pub async fn list_wallets<S, T>(db: &T) -> Result<Vec<WalletUserIsRevoked>>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    Ok(wallet_user::Entity::find()
        .select_only()
        .column(wallet_user::Column::WalletId)
        .column(wallet_user::Column::State)
        .column(wallet_user::Column::RevocationReason)
        .column(wallet_user::Column::RevocationDateTime)
        .column(wallet_user::Column::RecoveryCode)
        .expr_as(
            Expr::exists(recovery_code_is_denied_statement()),
            "recovery_code_is_denied",
        )
        .into_model::<WalletUserStateModel>()
        .all(db.connection())
        .await
        .map_err(PersistenceError::Execution)?
        .into_iter()
        .map(|model| {
            let state = model
                .state
                .parse()
                .expect("parsing the wallet user state from the database should always succeed");

            let revocation_registration =
                parse_revocation_registration(model.revocation_reason, model.revocation_date_time);

            WalletUserIsRevoked {
                wallet_id: model.wallet_id.into(),
                recovery_code: model.recovery_code.map(Into::into),
                state,
                revocation_registration,
                can_register_new_wallet: !model.recovery_code_is_denied,
            }
        })
        .collect())
}

pub async fn list_wallet_user_ids<S, T>(db: &T) -> Result<Vec<Uuid>>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    wallet_user::Entity::find()
        .select_only()
        .column(wallet_user::Column::Id)
        .into_tuple()
        .all(db.connection())
        .await
        .map_err(PersistenceError::Execution)
}

pub async fn create_wallet_user<S, T>(db: &T, user: WalletUserCreate) -> Result<Uuid>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    let user_id = Uuid::new_v4();
    let connection = db.connection();

    let (apple_attestation_id, android_attestation_id) = match user.attestation {
        WalletUserAttestationCreate::Apple {
            data,
            assertion_counter,
        } => {
            let id = Uuid::new_v4();

            wallet_user_apple_attestation::ActiveModel {
                id: Set(id),
                assertion_counter: Set((*assertion_counter).into()),
                attestation_data: Set(data),
            }
            .insert(connection)
            .await
            .map_err(PersistenceError::Execution)?;

            (Some(id), None)
        }
        WalletUserAttestationCreate::Android {
            certificate_chain,
            integrity_verdict_json,
            identifiers,
        } => {
            let id = Uuid::new_v4();

            wallet_user_android_attestation::ActiveModel {
                id: Set(id),
                certificate_chain: Set(certificate_chain),
                integrity_verdict_json: Set(integrity_verdict_json),
                brand: Set(identifiers.brand),
                model: Set(identifiers.model),
                os_version: Set(identifiers.os_version.map(|os_version| {
                    u32::from(os_version)
                        .try_into()
                        .expect("OsVersion u32 should always fit in i32")
                })),
                os_patch_level: Set(identifiers.os_patch_level.map(|os_patch_level| {
                    u32::from(os_patch_level)
                        .try_into()
                        .expect("PatchLevel u32 should always fit in i32")
                })),
            }
            .insert(connection)
            .await
            .map_err(PersistenceError::Execution)?;

            (None, Some(id))
        }
    };

    wallet_user::ActiveModel {
        id: Set(user_id),
        wallet_id: Set(user.wallet_id.into()),
        hw_pubkey_der: Set(user
            .hw_pubkey
            .to_public_key_der()
            .map_err(|error| PersistenceError::VerifyingKeyConversion(Box::new(error)))?
            .to_vec()),
        encrypted_pin_pubkey_sec1: Set(user.encrypted_pin_pubkey.value.data),
        pin_pubkey_iv: Set(user.encrypted_pin_pubkey.value.iv.0),
        pin_pubkey_kid: Set(user.encrypted_pin_pubkey.kid.into_inner()),
        encrypted_previous_pin_pubkey_sec1: Set(None),
        previous_pin_pubkey_iv: Set(None),
        previous_pin_pubkey_kid: Set(None),
        instruction_sequence_number: Set(0),
        pin_entries: Set(0),
        last_unsuccessful_pin: Set(None),
        state: Set(WalletUserState::Active.to_string()),
        revocation_reason: Set(None),
        revocation_date_time: Set(None),
        attestation_date_time: Set(user.attestation_date_time.into()),
        apple_attestation_id: Set(apple_attestation_id),
        android_attestation_id: Set(android_attestation_id),
        encrypted_revocation_code: Set(user.encrypted_revocation_code.value.into()),
        revocation_code_kid: Set(user.encrypted_revocation_code.kid.into_inner()),
        recovery_code: Set(None),
    }
    .insert(connection)
    .await
    .map_err(PersistenceError::Execution)?;

    Ok(user_id)
}

#[derive(FromQueryResult)]
struct PreviousPinPubkeyModel {
    encrypted_previous_pin_pubkey_sec1: Vec<u8>,
    previous_pin_pubkey_iv: Vec<u8>,
    previous_pin_pubkey_kid: String,
}

#[derive(FromQueryResult)]
struct InstructionChallengeModel {
    instruction_challenge: Vec<u8>,
    expiration_date_time: DateTimeWithTimeZone,
}

#[derive(FromQueryResult)]
struct AppleAttestationModel {
    assertion_counter: i64,
}

#[derive(FromQueryResult)]
struct AndroidAttestationModel {
    // All other columns are nullable, so without this column an absent attestation would be read as one without
    // details.
    #[expect(dead_code, reason = "only used to detect whether the attestation is present")]
    id: Uuid,
    brand: Option<String>,
    model: Option<String>,
    os_version: Option<i32>,
    os_patch_level: Option<i32>,
}

#[derive(FromQueryResult)]
struct WalletUserJoinedModel {
    state: String,
    id: Uuid,
    wallet_id: String,
    hw_pubkey_der: Vec<u8>,
    encrypted_pin_pubkey_sec1: Vec<u8>,
    pin_pubkey_iv: Vec<u8>,
    pin_pubkey_kid: String,
    #[sea_orm(nested)]
    previous_pin_pubkey: Option<PreviousPinPubkeyModel>,
    pin_entries: i16,
    last_unsuccessful_pin: Option<DateTimeWithTimeZone>,
    #[sea_orm(nested)]
    instruction_challenge: Option<InstructionChallengeModel>,
    instruction_sequence_number: i32,
    #[sea_orm(nested(prefix = "apple_"))]
    apple_attestation: Option<AppleAttestationModel>,
    #[sea_orm(nested(prefix = "android_"))]
    android_attestation: Option<AndroidAttestationModel>,
    encrypted_revocation_code: Vec<u8>,
    revocation_code_kid: String,
    revocation_reason: Option<String>,
    revocation_date_time: Option<DateTimeWithTimeZone>,
    recovery_code: Option<String>,
    recovery_code_is_denied: bool,
}

async fn find_wallet_user_by_condition<S, T>(db: &T, filter: impl IntoCondition) -> Result<WalletUserQueryResult>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    let Some(model) = wallet_user::Entity::find()
        .select_only()
        .column(wallet_user::Column::State)
        .column(wallet_user::Column::Id)
        .column(wallet_user::Column::WalletId)
        .column(wallet_user::Column::HwPubkeyDer)
        .column(wallet_user::Column::EncryptedPinPubkeySec1)
        .column(wallet_user::Column::PinPubkeyIv)
        .column(wallet_user::Column::PinPubkeyKid)
        .column(wallet_user::Column::EncryptedPreviousPinPubkeySec1)
        .column(wallet_user::Column::PreviousPinPubkeyIv)
        .column(wallet_user::Column::PreviousPinPubkeyKid)
        .column(wallet_user::Column::PinEntries)
        .column(wallet_user::Column::LastUnsuccessfulPin)
        .column(wallet_user::Column::EncryptedRevocationCode)
        .column(wallet_user::Column::RevocationCodeKid)
        .column(wallet_user::Column::RevocationReason)
        .column(wallet_user::Column::RevocationDateTime)
        .column(wallet_user::Column::RecoveryCode)
        .expr_as(
            Expr::exists(recovery_code_is_denied_statement()),
            "recovery_code_is_denied",
        )
        .column(wallet_user_instruction_challenge::Column::InstructionChallenge)
        .column(wallet_user_instruction_challenge::Column::ExpirationDateTime)
        .column(wallet_user::Column::InstructionSequenceNumber)
        .column_as(
            wallet_user_apple_attestation::Column::AssertionCounter,
            "apple_assertion_counter",
        )
        .column_as(wallet_user_android_attestation::Column::Id, "android_id")
        .column_as(wallet_user_android_attestation::Column::Brand, "android_brand")
        .column_as(wallet_user_android_attestation::Column::Model, "android_model")
        .column_as(wallet_user_android_attestation::Column::OsVersion, "android_os_version")
        .column_as(
            wallet_user_android_attestation::Column::OsPatchLevel,
            "android_os_patch_level",
        )
        .join(
            JoinType::LeftJoin,
            wallet_user::Relation::WalletUserInstructionChallenge.def(),
        )
        .join(
            JoinType::LeftJoin,
            wallet_user::Relation::WalletUserAppleAttestation.def(),
        )
        .join(
            JoinType::LeftJoin,
            wallet_user::Relation::WalletUserAndroidAttestation.def(),
        )
        .filter(filter)
        .into_model::<WalletUserJoinedModel>()
        .one(db.connection())
        .await
        .map_err(PersistenceError::Execution)?
    else {
        return Ok(QueryResult::NotFound);
    };

    let state: WalletUserState = model
        .state
        .parse()
        .expect("parsing the wallet user state from the database should always succeed");

    let encrypted_pin_pubkey = WithKid {
        value: Encrypted::new(
            model.encrypted_pin_pubkey_sec1,
            InitializationVector(model.pin_pubkey_iv),
        ),
        kid: Kid::try_from(model.pin_pubkey_kid).map_err(PersistenceError::KidConversion)?,
    };
    let encrypted_previous_pin_pubkey = model
        .previous_pin_pubkey
        .map(|previous| {
            Ok::<_, PersistenceError>(WithKid {
                value: Encrypted::new(
                    previous.encrypted_previous_pin_pubkey_sec1,
                    InitializationVector(previous.previous_pin_pubkey_iv),
                ),
                kid: Kid::try_from(previous.previous_pin_pubkey_kid).map_err(PersistenceError::KidConversion)?,
            })
        })
        .transpose()?;
    let encrypted_revocation_code = WithKid {
        value: SivEncrypted::dangerous_from_storage(model.encrypted_revocation_code),
        kid: Kid::try_from(model.revocation_code_kid).map_err(PersistenceError::KidConversion)?,
    };
    let instruction_challenge = model.instruction_challenge.map(|challenge| InstructionChallenge {
        bytes: challenge.instruction_challenge,
        expiration_date_time: DateTime::<Utc>::from(challenge.expiration_date_time),
    });

    let attestation = match (model.apple_attestation, model.android_attestation) {
        (Some(apple), None) => WalletUserAttestation::Apple {
            assertion_counter: AssertionCounter::from(
                u32::try_from(apple.assertion_counter).expect("assertion_counter should never be negative"),
            ),
        },
        (None, Some(android)) => {
            let os_version = android.os_version.map(|os_version| {
                u32::try_from(os_version)
                    .expect("os_version should never be negative")
                    .try_into()
                    .expect("os_version should parse correctly")
            });
            let os_patch_level = android.os_patch_level.map(|os_patch_level| {
                u32::try_from(os_patch_level)
                    .expect("os_patch_level should never be negative")
                    .try_into()
                    .expect("os_patch_level should parse correctly")
            });

            WalletUserAttestation::Android {
                identifiers: AndroidHardwareIdentifiers {
                    brand: android.brand,
                    model: android.model,
                    os_version,
                    os_patch_level,
                },
            }
        }
        // This is enforced by the CHECK statement on the table.
        _ => panic!("every wallet user should have either an Apple or an Android attestation"),
    };

    let revocation_registration = parse_revocation_registration(model.revocation_reason, model.revocation_date_time);

    let wallet_user = WalletUser {
        id: model.id,
        wallet_id: model.wallet_id.into(),
        encrypted_pin_pubkey,
        encrypted_previous_pin_pubkey,
        hw_pubkey: VerifyingKey::from_public_key_der(&model.hw_pubkey_der).unwrap(),
        unsuccessful_pin_entries: model.pin_entries.try_into().ok().unwrap_or(u8::MAX),
        last_unsuccessful_pin_entry: model.last_unsuccessful_pin.map(DateTime::<Utc>::from),
        instruction_challenge,
        instruction_sequence_number: u64::try_from(model.instruction_sequence_number).unwrap(),
        attestation,
        state,
        encrypted_revocation_code,
        revocation_registration,
        recovery_code: model.recovery_code.map(Into::into),
        recovery_code_is_denied: model.recovery_code_is_denied,
    };

    Ok(QueryResult::Found(Box::new(wallet_user)))
}

/// Find a user by its `wallet_id` and return it, if it exists.
/// Note that this function will also return blocked users.
pub async fn find_wallet_user_by_wallet_id<S, T>(db: &T, wallet_id: &WalletId) -> Result<WalletUserQueryResult>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    find_wallet_user_by_condition(db, wallet_user::COLUMN.wallet_id.eq(wallet_id.as_ref())).await
}

pub async fn find_wallet_user_state_by_wallet_id<S, T>(
    db: &T,
    wallet_id: &WalletId,
) -> Result<WalletUserStateQueryResult>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    let state = wallet_user::Entity::find()
        .select_only()
        .column(wallet_user::Column::State)
        .filter(wallet_user::COLUMN.wallet_id.eq(wallet_id.as_ref()))
        .into_tuple::<String>()
        .one(db.connection())
        .await
        .map_err(PersistenceError::Execution)?;

    match state {
        Some(state) => {
            let state: WalletUserState = state
                .parse()
                .expect("parsing the wallet user state from the database should always succeed");
            Ok(QueryResult::Found(Box::new(state)))
        }
        None => Ok(QueryResult::NotFound),
    }
}

pub async fn find_wallet_user_id_by_wallet_ids<S, T>(
    db: &T,
    wallet_ids: impl IntoIterator<Item = &String>,
) -> Result<HashMap<WalletId, Uuid>>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    Ok(wallet_user::Entity::find()
        .select_only()
        .column(wallet_user::Column::Id)
        .column(wallet_user::Column::WalletId)
        .filter(wallet_user::COLUMN.wallet_id.is_in(wallet_ids))
        .into_tuple::<(Uuid, String)>()
        .all(db.connection())
        .await
        .map_err(PersistenceError::Execution)?
        .into_iter()
        .map(|(wallet_user_id, wallet_id)| (wallet_id.into(), wallet_user_id))
        .collect())
}

pub async fn find_wallet_user_by_revocation_code<S, T>(
    db: &T,
    candidates: &[WithKid<SivEncrypted<RevocationCode>>],
) -> Result<WalletUserQueryResult>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    // A ciphertext only matches together with the kid of the key it was encrypted with. An empty `any` condition
    // matches nothing.
    let condition = candidates.iter().fold(Condition::any(), |condition, candidate| {
        condition.add(
            Condition::all()
                .add(
                    wallet_user::COLUMN
                        .encrypted_revocation_code
                        .eq(candidate.value.as_ref().to_vec()),
                )
                .add(wallet_user::COLUMN.revocation_code_kid.eq(candidate.kid.as_ref())),
        )
    });

    find_wallet_user_by_condition(db, condition).await
}

/// Returns the wallet user IDs per recovery code. The map contains an entry for every requested recovery code, with an
/// empty `Vec` for codes without wallet users.
pub async fn find_wallet_user_ids_by_recovery_codes<S, T>(
    db: &T,
    recovery_codes: &VecNonEmptyUnique<RecoveryCode>,
) -> Result<Vec<Uuid>>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    wallet_user::Entity::find()
        .select_only()
        .column(wallet_user::Column::Id)
        .filter(
            wallet_user::COLUMN
                .recovery_code
                .is_in(recovery_codes.iter().map(|code| code.as_ref().clone())),
        )
        .into_tuple::<Uuid>()
        .all(db.connection())
        .await
        .map_err(PersistenceError::Execution)
}

pub async fn find_wallet_user_states_by_recovery_code<S, T>(
    db: &T,
    recovery_code: &RecoveryCode,
) -> Result<Vec<WalletUserState>>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    let states = wallet_user::Entity::find()
        .select_only()
        .column(wallet_user::Column::State)
        .filter(wallet_user::COLUMN.recovery_code.eq(recovery_code.as_ref().as_str()))
        .into_tuple::<String>()
        .all(db.connection())
        .await
        .map_err(PersistenceError::Execution)?;

    Ok(states
        .into_iter()
        .map(|state| {
            state
                .parse()
                .expect("parsing the wallet user state from the database should always succeed")
        })
        .collect())
}

pub async fn clear_instruction_challenge<S, T>(db: &T, wallet_id: &WalletId) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    let stmt = Query::delete()
        .from_table(wallet_user_instruction_challenge::Entity)
        .and_where(
            wallet_user_instruction_challenge::COLUMN.wallet_user_id.in_subquery(
                Query::select()
                    .column(wallet_user::Column::Id)
                    .from(wallet_user::Entity)
                    .and_where(Expr::col(wallet_user::COLUMN.wallet_id).eq(wallet_id.as_ref()))
                    .to_owned(),
            ),
        )
        .to_owned();

    db.connection()
        .execute(&stmt)
        .await
        .map_err(PersistenceError::Execution)?;

    Ok(())
}

pub async fn update_instruction_challenge_and_sequence_number<S, T>(
    db: &T,
    wallet_id: &WalletId,
    instruction_challenge: InstructionChallenge,
    instruction_sequence_number: u64,
) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    update_instruction_sequence_number(db, wallet_id, instruction_sequence_number).await?;

    // insert a new instruction challenge, or update if one already exists with this wallet.id
    let stmt = Query::insert()
        .into_table(wallet_user_instruction_challenge::Entity)
        .columns([
            wallet_user_instruction_challenge::Column::Id,
            wallet_user_instruction_challenge::Column::WalletUserId,
            wallet_user_instruction_challenge::Column::InstructionChallenge,
            wallet_user_instruction_challenge::Column::ExpirationDateTime,
        ])
        .select_from(
            Query::select()
                .expr(Expr::value(Uuid::new_v4()))
                .column(wallet_user::Column::Id)
                .expr(Expr::value(instruction_challenge.bytes))
                .expr(Expr::value(instruction_challenge.expiration_date_time))
                .from(wallet_user::Entity)
                .and_where(Expr::col(wallet_user::COLUMN.wallet_id).eq(wallet_id.as_ref()))
                .to_owned(),
        )
        // this only occurs if the number of selected values do not match the number of columns
        .expect("number of columns should match number of values")
        .on_conflict(
            OnConflict::column(wallet_user_instruction_challenge::COLUMN.wallet_user_id)
                .update_columns([
                    wallet_user_instruction_challenge::Column::InstructionChallenge,
                    wallet_user_instruction_challenge::Column::ExpirationDateTime,
                ])
                .to_owned(),
        )
        .to_owned();

    db.connection()
        .execute(&stmt)
        .await
        .map_err(PersistenceError::Execution)?;

    Ok(())
}

pub async fn update_instruction_sequence_number<S, T>(
    db: &T,
    wallet_id: &WalletId,
    instruction_sequence_number: u64,
) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    update_fields(
        db,
        wallet_id,
        vec![(
            wallet_user::COLUMN.instruction_sequence_number,
            Expr::value(instruction_sequence_number),
        )],
    )
    .await
}

pub async fn register_unsuccessful_pin_entry<S, T>(
    db: &T,
    wallet_id: &WalletId,
    is_blocked: bool,
    datetime: DateTime<Utc>,
) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    update_pin_entries(
        db,
        wallet_id,
        // make sure the pin_entries column doesn't overflow
        Expr::cust_with_exprs(
            "least($1, $2)",
            vec![Expr::col(wallet_user::COLUMN.pin_entries).add(1), Expr::value(u8::MAX)],
        ),
        Some(datetime),
        is_blocked,
    )
    .await
}

pub async fn reset_unsuccessful_pin_entries<S, T>(db: &T, wallet_id: &WalletId) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    let datetime: Option<DateTime<Utc>> = None;
    update_pin_entries(db, wallet_id, Expr::value(0), datetime, false).await
}

pub async fn change_pin<S, T>(
    db: &T,
    wallet_id: &WalletId,
    new_encrypted_pin_pubkey: WithKid<Encrypted<VerifyingKey>>,
    user_state: WalletUserState,
) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    let mut fields = vec![
        (
            wallet_user::Column::EncryptedPinPubkeySec1,
            Expr::value(new_encrypted_pin_pubkey.value.data),
        ),
        (
            wallet_user::Column::PinPubkeyIv,
            Expr::value(new_encrypted_pin_pubkey.value.iv.0),
        ),
        (
            wallet_user::Column::PinPubkeyKid,
            Expr::value(new_encrypted_pin_pubkey.kid.into_inner()),
        ),
        (wallet_user::Column::State, Expr::value(user_state.to_string())),
    ];

    if !matches!(user_state, WalletUserState::RecoveringPin) {
        // During and after PIN recovery, the user's previous PIN is never needed anymore.
        fields.push((
            wallet_user::Column::EncryptedPreviousPinPubkeySec1,
            Expr::col(wallet_user::COLUMN.encrypted_pin_pubkey_sec1),
        ));
        fields.push((
            wallet_user::Column::PreviousPinPubkeyIv,
            Expr::col(wallet_user::COLUMN.pin_pubkey_iv),
        ));
        fields.push((
            wallet_user::Column::PreviousPinPubkeyKid,
            Expr::col(wallet_user::COLUMN.pin_pubkey_kid),
        ));
    }

    update_fields(db, wallet_id, fields).await
}

pub async fn update_encrypted_pin_pubkey<S, T>(
    db: &T,
    wallet_id: &WalletId,
    encrypted_pin_pubkey: WithKid<Encrypted<VerifyingKey>>,
) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    update_fields(
        db,
        wallet_id,
        vec![
            (
                wallet_user::Column::EncryptedPinPubkeySec1,
                Expr::value(encrypted_pin_pubkey.value.data),
            ),
            (
                wallet_user::Column::PinPubkeyIv,
                Expr::value(encrypted_pin_pubkey.value.iv.0),
            ),
            (
                wallet_user::Column::PinPubkeyKid,
                Expr::value(encrypted_pin_pubkey.kid.into_inner()),
            ),
        ],
    )
    .await
}

pub async fn commit_pin_change<S, T>(db: &T, wallet_id: &WalletId) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    wallet_user::Entity::update_many()
        .col_expr(
            wallet_user::COLUMN.encrypted_previous_pin_pubkey_sec1,
            Expr::cust("null"),
        )
        .col_expr(wallet_user::COLUMN.previous_pin_pubkey_iv, Expr::cust("null"))
        .col_expr(wallet_user::COLUMN.previous_pin_pubkey_kid, Expr::cust("null"))
        .filter(
            wallet_user::COLUMN
                .wallet_id
                .eq(wallet_id.as_ref())
                .and(wallet_user::COLUMN.encrypted_previous_pin_pubkey_sec1.is_not_null())
                .and(wallet_user::COLUMN.previous_pin_pubkey_iv.is_not_null()),
        )
        .exec(db.connection())
        .await
        .map(|_| ())
        .map_err(PersistenceError::Execution)
}

pub async fn rollback_pin_change<S, T>(db: &T, wallet_id: &WalletId) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    wallet_user::Entity::update_many()
        .col_expr(
            wallet_user::COLUMN.encrypted_pin_pubkey_sec1,
            Expr::col(wallet_user::COLUMN.encrypted_previous_pin_pubkey_sec1),
        )
        .col_expr(
            wallet_user::COLUMN.pin_pubkey_iv,
            Expr::col(wallet_user::COLUMN.previous_pin_pubkey_iv),
        )
        .col_expr(
            wallet_user::COLUMN.pin_pubkey_kid,
            Expr::col(wallet_user::COLUMN.previous_pin_pubkey_kid),
        )
        .col_expr(
            wallet_user::COLUMN.encrypted_previous_pin_pubkey_sec1,
            Expr::cust("null"),
        )
        .col_expr(wallet_user::COLUMN.previous_pin_pubkey_iv, Expr::cust("null"))
        .col_expr(wallet_user::COLUMN.previous_pin_pubkey_kid, Expr::cust("null"))
        .filter(
            wallet_user::COLUMN
                .wallet_id
                .eq(wallet_id.as_ref())
                .and(wallet_user::COLUMN.encrypted_previous_pin_pubkey_sec1.is_not_null())
                .and(wallet_user::COLUMN.previous_pin_pubkey_iv.is_not_null()),
        )
        .exec(db.connection())
        .await
        .map(|_| ())
        .map_err(PersistenceError::Execution)
}

async fn update_pin_entries<S, T>(
    db: &T,
    wallet_id: &WalletId,
    pin_entries: SimpleExpr,
    datetime: Option<DateTime<Utc>>,
    is_blocked: bool,
) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    let mut query = wallet_user::Entity::update_many();
    if is_blocked {
        query = query.col_expr(
            wallet_user::COLUMN.state,
            Expr::value(WalletUserState::Blocked.to_string()),
        );
    }

    query
        .col_expr(wallet_user::COLUMN.pin_entries, pin_entries)
        .col_expr(wallet_user::COLUMN.last_unsuccessful_pin, Expr::value(datetime))
        .filter(wallet_user::COLUMN.wallet_id.eq(wallet_id.as_ref()))
        .exec(db.connection())
        .await
        .map(|_| ())
        .map_err(PersistenceError::Execution)
}

async fn update_fields<S, T, C>(db: &T, wallet_id: &WalletId, col_values: Vec<(C, SimpleExpr)>) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
    C: IntoIden,
{
    col_values
        .into_iter()
        .fold(wallet_user::Entity::update_many(), |stmt, col_value| {
            stmt.col_expr(col_value.0, col_value.1)
        })
        .filter(wallet_user::COLUMN.wallet_id.eq(wallet_id.as_ref()))
        .exec(db.connection())
        .await
        .map(|_| ())
        .map_err(PersistenceError::Execution)
}

pub async fn update_apple_assertion_counter<S, T>(
    db: &T,
    wallet_id: &WalletId,
    assertion_counter: AssertionCounter,
) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    wallet_user_apple_attestation::Entity::update_many()
        .col_expr(
            wallet_user_apple_attestation::COLUMN.assertion_counter,
            Expr::value(i64::from(*assertion_counter)),
        )
        .filter(
            wallet_user_apple_attestation::COLUMN.id.in_subquery(
                Query::select()
                    .column(wallet_user::Column::AppleAttestationId)
                    .from(wallet_user::Entity)
                    .and_where(Expr::col(wallet_user::COLUMN.wallet_id).eq(wallet_id.as_ref()))
                    .to_owned(),
            ),
        )
        .exec(db.connection())
        .await
        .map_err(PersistenceError::Execution)?;

    Ok(())
}

pub async fn transition_wallet_user_state<S, T>(
    db: &T,
    wallet_user_id: Uuid,
    from_state: WalletUserState,
    to_state: WalletUserState,
) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    // revocation is irreversible
    assert!(
        from_state != WalletUserState::Revoked,
        "Wallet user is in a revoked state, cannot transition to: '{}'",
        to_state
    );

    let result = wallet_user::Entity::update_many()
        .col_expr(wallet_user::COLUMN.state, Expr::value(to_state.to_string()))
        .filter(
            wallet_user::COLUMN
                .id
                .eq(wallet_user_id)
                .and(wallet_user::COLUMN.state.eq(from_state.to_string())),
        )
        .exec(db.connection())
        .await
        .map_err(PersistenceError::Execution)?;

    match result.rows_affected {
        0 => Err(PersistenceError::NoRowsUpdated),
        1 => Ok(()),
        _ => panic!("multiple `wallet_user`s with the same `wallet_id`"),
    }
}

pub async fn reset_wallet_user_state<S, T>(db: &T, wallet_user_id: Uuid) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    let result = wallet_user::Entity::update_many()
        .col_expr(
            wallet_user::COLUMN.state,
            Expr::value(WalletUserState::Active.to_string()),
        )
        .filter(
            wallet_user::COLUMN
                .id
                .eq(wallet_user_id)
                // revocation is irreversible
                .and(wallet_user::COLUMN.state.ne(WalletUserState::Revoked.to_string())),
        )
        .exec(db.connection())
        .await
        .map_err(PersistenceError::Execution)?;

    match result.rows_affected {
        0 => Err(PersistenceError::NoRowsUpdated),
        1 => Ok(()),
        _ => panic!("multiple `wallet_user`s with the same `wallet_id`"),
    }
}

pub async fn store_recovery_code<S, T>(db: &T, wallet_id: &WalletId, recovery_code: RecoveryCode) -> Result<()>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    let result = wallet_user::Entity::update_many()
        .col_expr(
            wallet_user::COLUMN.recovery_code,
            Expr::value(recovery_code.to_string()),
        )
        .filter(
            wallet_user::COLUMN
                .wallet_id
                .eq(wallet_id.as_ref())
                .and(wallet_user::COLUMN.recovery_code.is_null()),
        )
        .exec(db.connection())
        .await
        .map_err(PersistenceError::Execution)?;

    match result.rows_affected {
        0 => Err(PersistenceError::NoRowsUpdated),
        1 => Ok(()),
        _ => panic!("multiple `wallet_user`s with the same `wallet_id`"),
    }
}

pub async fn has_multiple_active_accounts_by_recovery_code<S, T>(db: &T, recovery_code: &RecoveryCode) -> Result<bool>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    let count: u64 = wallet_user::Entity::find()
        .filter(
            wallet_user::COLUMN
                .recovery_code
                .eq(recovery_code.as_ref().as_str())
                .and(wallet_user::COLUMN.state.is_not_in([
                    WalletUserState::Transferred.to_string(),
                    WalletUserState::Revoked.to_string(),
                ])),
        )
        .count(db.connection())
        .await
        .map_err(PersistenceError::Execution)?;

    Ok(count > 1)
}

pub async fn revoke_wallets<S, T>(
    db: &T,
    wallet_user_ids: Vec<Uuid>,
    revocation_reason: RevocationReason,
    revocation_date_time: DateTime<Utc>,
) -> Result<u64>
where
    S: ConnectionTrait,
    T: PersistenceConnection<S>,
{
    let result = wallet_user::Entity::update_many()
        .col_expr(
            wallet_user::COLUMN.state,
            Expr::value(WalletUserState::Revoked.to_string()),
        )
        .col_expr(
            wallet_user::COLUMN.revocation_reason,
            Expr::value(revocation_reason.to_string()),
        )
        .col_expr(
            wallet_user::COLUMN.revocation_date_time,
            Expr::value(revocation_date_time),
        )
        .filter(
            wallet_user::COLUMN
                .id
                .is_in(wallet_user_ids)
                .and(wallet_user::COLUMN.state.ne(WalletUserState::Revoked.to_string()))
                .and(wallet_user::COLUMN.revocation_reason.is_null())
                .and(wallet_user::COLUMN.revocation_date_time.is_null()),
        )
        .exec(db.connection())
        .await
        .map_err(PersistenceError::Execution)?;

    Ok(result.rows_affected)
}
