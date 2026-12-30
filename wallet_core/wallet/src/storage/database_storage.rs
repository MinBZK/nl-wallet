use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::PathBuf;

use attestation_data::credential_payload::CredentialContents;
use attestation_data::disclosure_type::DisclosureType;
use attestation_data::organization::Organization;
use attestation_data::validity::ValidityWindow;
use attestation_types::credential_format::Format;
use attestation_types::credential_kind::CredentialKind;
use attestation_types::status_claim::StatusClaim;
use chrono::DateTime;
use chrono::Utc;
use cose::cbor_deserialize;
use cose::cbor_serialize;
use entity::attestation;
use entity::attestation::AttestationFormat;
use entity::attestation::AttestationMetadataModel;
use entity::attestation::ExtendedTypesModel;
use entity::attestation_copy;
use entity::compressed_blob::CompressedBlob;
use entity::deletion_event;
use entity::disclosure_event;
use entity::disclosure_event::EventStatus;
use entity::disclosure_event_attestation;
use entity::issuance_event;
use entity::issuance_event_attestation;
use entity::keyed_data;
use entity::revocation_info;
use futures::try_join;
use itertools::Itertools;
use mdoc::MdocStatus;
use mdoc::holder::Mdoc;
use openid4vc::wallet_issuance::credential::CredentialWithMetadata;
use openid4vc::wallet_issuance::credential::IssuedCredentialCopies;
use openid4vc::wallet_issuance::credential::MdocCopy;
use openid4vc::wallet_issuance::credential::SdJwtCopy;
use platform_support::hw_keystore::PlatformEncryptionKey;
use sd_jwt::sd_jwt::DecodedSdJwt;
use sea_orm::ActiveModelTrait;
use sea_orm::ColumnTrait;
use sea_orm::Condition;
use sea_orm::ConnectionTrait;
use sea_orm::EntityTrait;
use sea_orm::ExprTrait;
use sea_orm::QueryFilter;
use sea_orm::QueryOrder;
use sea_orm::QueryResult;
use sea_orm::QuerySelect;
use sea_orm::Set;
use sea_orm::StatementBuilder;
use sea_orm::TransactionSession;
use sea_orm::TransactionTrait;
use sea_orm::prelude::Json;
use sea_orm::sea_query::Alias;
use sea_orm::sea_query::Asterisk;
use sea_orm::sea_query::BinOper;
use sea_orm::sea_query::Expr;
use sea_orm::sea_query::Func;
use sea_orm::sea_query::IntoColumnRef;
use sea_orm::sea_query::IntoCondition;
use sea_orm::sea_query::OnConflict;
use sea_orm::sea_query::Order;
use sea_orm::sea_query::Query;
use sea_orm::sea_query::SimpleExpr;
#[cfg(any(test, feature = "test"))]
use sea_orm::sqlx::SqliteConnection;
use token_status_list::verification::verifier::RevocationStatus;
use tokio::fs;
use tracing::warn;
#[cfg(not(debug_assertions))]
use utils::built_info::db_version_identifier;
use utils::generator::Generator;
use utils::vec_at_least::IntoNonEmptyIterator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use uuid::Uuid;

use super::DatabaseExport;
use super::Storage;
use super::StorageError;
use super::StorageResult;
use super::StorageState;
use super::StoredAttestation;
use super::StoredAttestationMetadata;
use super::TempFile;
use super::WithKeyIdentifier;
use super::attestation_copy::StoredAttestationCopy;
use super::data::KeyedData;
use super::database::Database;
use super::database::SqliteUrl;
use super::event_log::WalletEvent;
use super::key_file;
use super::sql_cipher_key::SqlCipherKey;
use crate::AttestationIdentity;
use crate::AttestationPresentation;
use crate::DisclosureStatus;
use crate::storage::revocation_info::RevocationInfo;

const KEY_FILE_SUFFIX: &str = "_db";
const DATABASE_FILE_EXT: &str = "db";
const KEY_IDENTIFIER_PREFIX: &str = "keyfile_";

fn key_file_alias_for_name(database_name: &str) -> String {
    // Append suffix to database name to get key file alias
    format!("{database_name}{KEY_FILE_SUFFIX}")
}

fn key_identifier_for_key_file(alias: &str) -> String {
    format!("{KEY_IDENTIFIER_PREFIX}{alias}")
}

/// This is the implementation of [`Storage`] as used by the [`crate::Wallet`]. Its responsibilities are:
///
/// * Managing the lifetime of one or more [`Database`] instances by combining its functionality with encrypted key
///   files. This also includes deleting the database and key file when the [`clear`] method is called.
/// * Communicating the current state of the database through the [`state`] method.
/// * Executing queries on the database by accepting / returning data structures that are used by [`crate::Wallet`].
#[derive(Debug)]
pub struct DatabaseStorage<K> {
    database_name: Cow<'static, str>,
    storage_path: PathBuf,
    open_database: Option<OpenDatabaseStorage<K>>,
}

#[derive(Debug)]
struct OpenDatabaseStorage<K> {
    database: Database,
    key_file_key: K,

    /// For in-memory test databases, an extra connection kept open for as long as the database is
    /// open. A `sqlite::memory:` database is a shared-cache database that SQLite destroys the
    /// instant no connection to it remains open, so this "anchor" keeps it (and its migrated
    /// tables) alive even if the connection pool closes or replaces its own connection. Always
    /// `None` for file-backed databases, which persist on disk regardless.
    #[cfg(any(test, feature = "test"))]
    _in_memory_anchor: Option<SqliteConnection>,
}

/// Determines how the attestation type of a requested [`CredentialKind`] is matched against the stored attestations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AttestationTypeMatch {
    /// A stored attestation matches only if its own attestation type is the requested attestation type.
    Exact,
    /// In addition to an exact match, a stored attestation matches if its type metadata extends the requested
    /// attestation type. As only SD-JWT type metadata provides an extension mechanism, this can never match an
    /// attestation stored in the mdoc format.
    IncludingExtendedTypes,
}

/// Returns the condition that matches the stored attestations of a single [`CredentialKind`], i.e. the combination of
/// an attestation type and a format.
fn condition_for_credential_kind(credential_kind: CredentialKind, type_match: AttestationTypeMatch) -> Condition {
    let CredentialKind {
        attestation_type,
        format,
    } = credential_kind;

    // If extended types are included, one of the extended attestation types may match as well. Note that this results
    // in the following query:
    //
    // EXISTS(SELECT * FROM json_each(attestation.extended_types)
    //                 AS extended_attestation_type
    //                 WHERE extended_attestation_type.value = {attestation_type})
    let extended_type_condition = match (type_match, format) {
        (AttestationTypeMatch::IncludingExtendedTypes, Format::SdJwt) => Some(Expr::exists(
            Query::select()
                .column(Asterisk)
                .from_function(
                    Func::cust("json_each").arg(attestation::COLUMN.extended_types.into_expr()),
                    "extended_attestation_type",
                )
                .and_where(Expr::col(("extended_attestation_type", "value")).eq(attestation_type.clone()))
                .take(),
        )),
        (AttestationTypeMatch::IncludingExtendedTypes, Format::MsoMdoc) | (AttestationTypeMatch::Exact, _) => None,
    };

    // Either the `attestation_type` column or, if included, one of the extended types should match.
    let attestation_type_condition = Condition::any()
        .add(attestation::COLUMN.attestation_type.eq(attestation_type))
        .add_option(extended_type_condition);

    Condition::all().add(attestation_type_condition).add(
        attestation::COLUMN
            .attestation_format
            .eq(AttestationFormat::from(format)),
    )
}

/// Returns the condition that matches the stored attestations of any of the requested [`CredentialKind`]s. An empty set
/// of credential kinds results in an empty `Condition::any()`, which sea-query renders as a constant `FALSE` and which
/// therefore matches no attestation at all.
fn condition_for_credential_kinds(
    credential_kinds: HashSet<CredentialKind>,
    type_match: AttestationTypeMatch,
) -> Condition {
    credential_kinds
        .into_iter()
        .fold(Condition::any(), |condition, credential_kind| {
            condition.add(condition_for_credential_kind(credential_kind, type_match))
        })
}

impl<K> DatabaseStorage<K> {
    pub fn new(database_name: Cow<'static, str>, storage_path: PathBuf) -> Self {
        DatabaseStorage {
            database_name,
            storage_path,
            open_database: None,
        }
    }

    // Helper method, should be called before accessing database.
    fn database(&self) -> StorageResult<&Database> {
        let database = &self.open_database.as_ref().ok_or(StorageError::NotOpened)?.database;

        Ok(database)
    }

    fn database_path_for_name(&self) -> PathBuf {
        let name = &self.database_name;

        // Get path to database as "<storage_path>/<name>.db"
        cfg_select! {
            debug_assertions => self.storage_path.join(format!("{name}.{DATABASE_FILE_EXT}")),
            _ => {
                // Temporarily hack to prevent backwards compatibility problems by including
                // db version identifier. Should be removed when doing PVW-4707.
                let version = db_version_identifier();
                self.storage_path.join(format!("{name}-{version}.{DATABASE_FILE_EXT}"))
            }
        }
    }

    fn temp_path_for_name(&self) -> TempFile {
        let name = &self.database_name;
        let ext = crypto::utils::random_string(8);
        // TODO: PVW-6667 Use cache dir instead of storage dir
        TempFile(self.storage_path.join(format!("{name}.{ext}")))
    }

    async fn execute_query<S>(&self, query: S) -> StorageResult<Option<QueryResult>>
    where
        S: StatementBuilder,
    {
        let query_result = self.database()?.connection().query_one(&query).await?;
        Ok(query_result)
    }

    /// Returns a [`SimpleExpr`], comparing whether `timestamp_column` is newer than 31 days.
    fn newer_than_31_days(timestamp_column: impl IntoColumnRef) -> SimpleExpr {
        SimpleExpr::Binary(
            Box::new(SimpleExpr::Column(timestamp_column.into_column_ref())),
            BinOper::GreaterThan,
            Box::new(SimpleExpr::Custom("DATETIME('now', '-31 day')".into())),
        )
    }

    async fn query_unique_attestations(
        &self,
        condition: Option<Condition>,
    ) -> StorageResult<Vec<StoredAttestationCopy>> {
        let database = self.database()?;

        // As this query only contains one `MIN()` aggregate function, the columns that
        // do not appear in the `GROUP BY` clause are taken from whichever `attestation_copy`
        // row has the lowest disclosure count. This uses the "bare columns in aggregate
        // queries" feature that SQLite provides.
        //
        // See: https://www.sqlite.org/lang_select.html#bare_columns_in_an_aggregate_query
        let select = attestation_copy::Entity::find()
            .select_only()
            .inner_join(attestation::Entity)
            .column(attestation_copy::Column::Id)
            .column(attestation_copy::Column::AttestationId)
            .column(attestation_copy::Column::KeyIdentifier)
            .column(attestation_copy::Column::Attestation)
            .column(attestation::Column::AttestationFormat)
            .column(attestation::Column::Expiration)
            .column(attestation::Column::NotBefore)
            .column(attestation::Column::Metadata)
            .column(attestation::Column::IssuerRegistration)
            .expr_as(
                Func::cust("json_group_array").arg(Expr::col(attestation_copy::COLUMN.revocation_status)),
                "revocation_statuses",
            )
            .column_as(attestation_copy::Column::DisclosureCount.min(), "disclosure_count")
            .group_by(attestation_copy::COLUMN.attestation_id)
            .order_by(attestation_copy::COLUMN.id, Order::Asc);

        let select = match condition {
            Some(condition) => select.filter(condition),
            None => select,
        };

        let attestations = select
            .into_tuple()
            .all(database.connection())
            .await?
            .into_iter()
            .map(
                |(
                    attestation_copy_id,
                    attestation_id,
                    key_identifier,
                    attestation_bytes,
                    attestation_format,
                    expiration,
                    not_before,
                    metadata,
                    issuer_registration,
                    revocation_statuses,
                ): (
                    _,
                    _,
                    _,
                    CompressedBlob,
                    _,
                    _,
                    _,
                    AttestationMetadataModel,
                    serde_json::Value,
                    String,
                )| {
                    let attestation = match attestation_format {
                        AttestationFormat::Mdoc => {
                            let issuer_signed = cbor_deserialize(attestation_bytes.decompress()?.as_slice())?;
                            let mdoc = Mdoc::dangerous_parse_unverified(issuer_signed)?;

                            WithKeyIdentifier {
                                key_identifier,
                                data: StoredAttestation::MsoMdoc(mdoc),
                            }
                        }
                        AttestationFormat::SdJwt => {
                            let sd_jwt = DecodedSdJwt::dangerous_parse_unverified(
                                // Since we put utf-8 bytes into the database, we are certain we also get them out.
                                String::from_utf8(attestation_bytes.decompress()?).unwrap().as_str(),
                            )?;
                            WithKeyIdentifier {
                                key_identifier,
                                data: StoredAttestation::SdJwt(sd_jwt),
                            }
                        }
                    };

                    let metadata = match metadata {
                        AttestationMetadataModel::TypeMetadata(documents) => {
                            StoredAttestationMetadata::TypeMetadata(documents.to_normalized()?)
                        }
                        AttestationMetadataModel::CredentialMetadata(credential_metadata) => {
                            StoredAttestationMetadata::CredentialMetadata(credential_metadata)
                        }
                    };

                    let revocation_status_raw: Vec<Option<String>> = serde_json::from_str(&revocation_statuses)?;
                    let revocation_statuses: Vec<Option<RevocationStatus>> = revocation_status_raw
                        .into_iter()
                        .map(|status| {
                            status.map(|status| status.parse().expect("stored revocation status should be parseable"))
                        })
                        .collect_vec();

                    let stored_copy = StoredAttestationCopy {
                        attestation_id,
                        attestation_copy_id,
                        attestation,
                        metadata,
                        issuer_registration: serde_json::from_value(issuer_registration)?,
                        revocation_status: determine_revocation_status(&revocation_statuses),
                        validity_window: ValidityWindow {
                            valid_until: expiration,
                            valid_from: not_before,
                        },
                    };

                    Ok(stored_copy)
                },
            )
            .collect::<Result<_, StorageError>>()?;

        Ok(attestations)
    }

    /// Returns a single attestation copy for each stored attestation that matches any of the requested
    /// [`CredentialKind`]s, with the attestation types matched according to `type_match`. The optional `condition` is
    /// applied to all matches using AND.
    async fn query_unique_attestations_by_credential_kinds(
        &self,
        credential_kinds: HashSet<CredentialKind>,
        type_match: AttestationTypeMatch,
        condition: Option<Condition>,
    ) -> StorageResult<Vec<StoredAttestationCopy>> {
        // Requesting no credential kinds can never match an attestation, so skip querying the database entirely.
        if credential_kinds.is_empty() {
            return Ok(vec![]);
        }

        // The credential kind conditions are joined with AND.
        let condition = condition
            .unwrap_or_else(Condition::all)
            .add(condition_for_credential_kinds(credential_kinds, type_match));

        self.query_unique_attestations(Some(condition)).await
    }

    fn combine_events(
        issuance_events: Vec<(issuance_event::Model, issuance_event_attestation::Model)>,
        disclosure_events: Vec<(disclosure_event::Model, Option<disclosure_event_attestation::Model>)>,
        deletion_events: Vec<deletion_event::Model>,
    ) -> StorageResult<Vec<WalletEvent>> {
        // Collect issuance events into a Vec of WalletEvents
        let mut wallet_events = issuance_events
            .into_iter()
            .map(|(event, event_attestation)| {
                let attestation =
                    serde_json::from_value::<AttestationPresentation>(event_attestation.attestation_presentation)?;

                Ok(WalletEvent::Issuance {
                    id: event.id,
                    attestation: Box::new(attestation),
                    timestamp: event.timestamp,
                    renewed: event_attestation.renewed,
                })
            })
            .collect::<Result<Vec<_>, serde_json::Error>>()?;

        // Deduplicate disclosure events and add the related attestations
        let disclosure_events = disclosure_events.into_iter().try_fold(
            HashMap::<Uuid, WalletEvent>::new(),
            |mut acc, (event, att_opt)| {
                // Lookup wallet_event or create new one
                let wallet_event = acc.entry(event.id).or_insert_with(|| {
                    // Unwrapping here is safe since the organization has been parsed before
                    // TODO: PVW-5917 replace with proper error
                    let organization = serde_json::from_str(&event.organization).unwrap();
                    WalletEvent::Disclosure {
                        id: event.id,
                        attestations: Default::default(),
                        timestamp: event.timestamp,
                        organization,
                        status: event.status,
                        r#type: event.r#type.into(),
                    }
                });

                // Add related attestation to the wallet_event if it exists
                if let Some(att) = att_opt {
                    let attestation = serde_json::from_value::<AttestationPresentation>(att.attestation_presentation)?;

                    let WalletEvent::Disclosure { attestations, .. } = wallet_event else {
                        panic!("should always be a disclosure event");
                    };
                    attestations.push(attestation);
                }

                StorageResult::Ok(acc)
            },
        )?;

        // Collect deletion events
        let mut deletion_events = deletion_events
            .into_iter()
            .map(|event| {
                let attestation = serde_json::from_value::<AttestationPresentation>(event.attestation_presentation)?;

                Ok(WalletEvent::Deletion {
                    id: event.id,
                    timestamp: event.timestamp,
                    attestation: Box::new(attestation),
                })
            })
            .collect::<Result<Vec<_>, serde_json::Error>>()?;

        // Merge issuance, disclosure and deletion events
        wallet_events.append(&mut disclosure_events.into_values().collect());
        wallet_events.append(&mut deletion_events);

        // Sort by timestamp descending
        wallet_events.sort_by(|a, b| b.timestamp().cmp(a.timestamp()));

        Ok(wallet_events)
    }
}

impl<K> DatabaseStorage<K>
where
    K: PlatformEncryptionKey,
{
    /// This helper method uses [`get_or_create_key_file`] and the utilities in [`platform_support`]
    /// to construct a [`SqlCipherKey`]
    async fn key_for_name(&self) -> StorageResult<(K, SqlCipherKey)> {
        let name = &self.database_name;
        let key_file_alias = key_file_alias_for_name(name);
        let key_file_key_identifier = key_identifier_for_key_file(&key_file_alias);

        // Get or create the encryption key for the key file contents. The identifier used
        // for this should be globally unique. If this is not the case, the same database is
        // being opened multiple times, which is a programmer error and should result in a panic.
        let key_file_key = K::new_unique(&key_file_key_identifier).unwrap_or_else(|| {
            panic!("database key file key identifier ('{key_file_key_identifier}') is already in use")
        });

        // Get database key of the correct length including a salt, stored in encrypted file.
        let key_bytes = key_file::get_or_create_key_file(
            &self.storage_path,
            &key_file_alias,
            &key_file_key,
            SqlCipherKey::size_with_salt(),
        )
        .await?;
        let key = SqlCipherKey::try_from(key_bytes.as_slice())?;

        Ok((key_file_key, key))
    }

    /// This helper method uses [`get_or_create_key_file`] and the utilities in [`platform_support`]
    /// to construct a [`SqliteUrl`] and a [`SqlCipherKey`], which in turn are used to create a [`Database`]
    /// instance.
    async fn open_encrypted_database(&self) -> StorageResult<OpenDatabaseStorage<K>> {
        let database_path = self.database_path_for_name();
        let (key_file_key, key) = self.key_for_name().await?;

        // Open database at the path, encrypted using the key
        let database = Database::open(SqliteUrl::File(database_path), key).await?;
        let open_database = OpenDatabaseStorage {
            database,
            key_file_key,
            // File-backed databases live on disk and need no anchor connection.
            #[cfg(any(test, feature = "test"))]
            _in_memory_anchor: None,
        };

        Ok(open_database)
    }
}

#[async_trait::async_trait]
impl<K> Storage for DatabaseStorage<K>
where
    K: PlatformEncryptionKey + Send + Sync,
{
    /// Indicate whether there is no database on disk, there is one but it is unopened
    /// or the database is currently open.
    async fn state(&self) -> StorageResult<StorageState> {
        if self.open_database.is_some() {
            return Ok(StorageState::Opened);
        }

        let database_path = self.database_path_for_name();

        if fs::try_exists(database_path).await? {
            return Ok(StorageState::Unopened);
        }

        Ok(StorageState::Uninitialized)
    }

    /// Load a database, creating a new key file and database file if necessary.
    async fn open(&mut self) -> StorageResult<()> {
        if self.open_database.is_some() {
            return Err(StorageError::AlreadyOpened);
        }

        let open_database = self.open_encrypted_database().await?;
        self.open_database.replace(open_database);

        Ok(())
    }

    async fn export(&mut self) -> StorageResult<DatabaseExport> {
        let SqliteUrl::File(database_path) = self.database()?.url.clone() else {
            return Err(StorageError::OnlyFileStorageExport);
        };

        if let Some(open_database) = self.open_database.take() {
            open_database.database.close().await?;
        }

        let (_, key) = self.key_for_name().await?;

        let export_file = self.temp_path_for_name();
        let result = tokio::task::spawn_blocking(move || {
            let connection = rusqlite::Connection::open(database_path)?;
            connection.pragma_update(None, "key", String::from(key))?;

            let export_key = SqlCipherKey::new_random_with_salt();
            let export_path = export_file.0.to_str().ok_or(StorageError::InvalidDatabaseFileName)?;
            connection.execute(
                "ATTACH DATABASE ?1 AS export KEY ?2",
                [export_path, &String::from(export_key)],
            )?;
            connection.query_row("SELECT sqlcipher_export('export')", [], |row| {
                row.get::<_, Option<i32>>(0)
            })?;
            connection.execute("DETACH DATABASE export", [])?;

            let data = std::fs::read(&export_file)?;
            StorageResult::Ok(DatabaseExport::new(export_key, data))
        })
        .await?;

        self.open().await?;

        result
    }

    /// Prepare the database import by importing the provided database export into a temporary file.
    async fn prepare_import(&mut self, export: DatabaseExport) -> StorageResult<TempFile> {
        // Closing database to allow key_file_key to be used
        if let Some(open_database) = self.open_database.take() {
            open_database.database.close().await?;
        }

        let (_, key) = self.key_for_name().await?;

        let database_file = self.temp_path_for_name();
        let import_file = self.temp_path_for_name();
        let result = tokio::task::spawn_blocking(move || {
            std::fs::write(&database_file, "")?;
            std::fs::write(&import_file, export.data)?;

            let connection = rusqlite::Connection::open(&import_file.0)?;
            connection.pragma_update(None, "key", String::from(export.key).as_str())?;

            let database_path = database_file.0.to_str().ok_or(StorageError::InvalidDatabaseFileName)?;
            connection.execute(
                "ATTACH DATABASE ?1 AS encrypted KEY ?2",
                [database_path, &String::from(key)],
            )?;
            connection.query_row("SELECT sqlcipher_export('encrypted')", [], |row| {
                row.get::<_, Option<i32>>(0)
            })?;
            connection.execute("DETACH DATABASE encrypted", [])?;

            StorageResult::Ok(database_file)
        })
        .await?;

        self.open().await?;

        result
    }

    /// Commit the prepared import by first retrieving all keyed data from the existing database, then switching over
    /// to the newly imported (encrypted) database, after which the keyed data is then updated in the imported database.
    async fn commit_import(&mut self, database_file: TempFile) -> StorageResult<()> {
        // Fetch all keyed data of the existing database before import
        let destination_keyed_data: Vec<(String, Json)> = keyed_data::Entity::find()
            .into_tuple()
            .all(self.database()?.connection())
            .await?;

        self.open_database
            .take()
            .expect("the database is assumed to be open at this point")
            .database
            .close()
            .await?;

        // Rename the imported database file to the name of the existing database
        // A rename will be atomic, but it needs to be on the same filesystem
        tokio::fs::rename(&database_file, self.database_path_for_name()).await?;

        // Update the keyed data in the imported database
        self.open().await?;
        let tx = self.database()?.connection().begin().await?;
        for (key, json) in destination_keyed_data {
            keyed_data::Entity::update_many()
                .col_expr(keyed_data::COLUMN.data, Expr::value(json))
                .filter(keyed_data::COLUMN.key.eq(key))
                .exec(&tx)
                .await?;
        }
        tx.commit().await?;

        Ok(())
    }

    /// Clear the contents of the database by closing it and removing both database and key file.
    async fn clear(&mut self) {
        // Take the Database from the Option<> so that close_and_delete() can consume it.
        if let Some(open_database) = self.open_database.take() {
            if let Err(error) = open_database.database.close_and_delete().await {
                warn!("Could not close and delete database: {}", error);
            }

            let key_file_alias = key_file_alias_for_name(&self.database_name);
            if let Err(error) = key_file::delete_key_file(&self.storage_path, &key_file_alias).await {
                warn!("Could not delete database key file: {}", error);
            }

            if let Err(error) = open_database.key_file_key.delete().await {
                warn!("Could not delete database key file key: {}", error);
            }
        }
    }

    /// Get data entry from the key-value table, if present.
    async fn fetch_data<D: KeyedData>(&self) -> StorageResult<Option<D>> {
        let database = self.database()?;

        let data = keyed_data::Entity::find_by_id(D::KEY)
            .one(database.connection())
            .await?
            .map(|m| serde_json::from_value::<D>(m.data))
            .transpose()?;

        Ok(data)
    }

    /// Insert data entry in the key-value table, which will return an error when one is already present.
    async fn insert_data<D: KeyedData + Sync>(&mut self, data: &D) -> StorageResult<()> {
        let database = self.database()?;

        let _ = keyed_data::ActiveModel {
            key: Set(D::KEY.to_string()),
            data: Set(serde_json::to_value(data)?),
        }
        .insert(database.connection())
        .await?;

        Ok(())
    }

    /// Update data entry in the key-value table using the provided key,
    /// inserting the data if it is not already present.
    async fn upsert_data<D: KeyedData + Sync>(&mut self, data: &D) -> StorageResult<()> {
        let database = self.database()?;

        let model = keyed_data::ActiveModel {
            key: Set(D::KEY.to_string()),
            data: Set(serde_json::to_value(data)?),
        };
        keyed_data::Entity::insert(model)
            .on_conflict(
                OnConflict::column(keyed_data::COLUMN.key)
                    .update_column(keyed_data::COLUMN.data)
                    .to_owned(),
            )
            .exec(database.connection())
            .await?;

        Ok(())
    }

    async fn delete_data<D: KeyedData + Sync>(&mut self) -> StorageResult<()> {
        let database = self.database()?;

        keyed_data::Entity::delete_by_id(D::KEY.to_string())
            .exec(database.connection())
            .await?;

        Ok(())
    }

    async fn insert_credentials(
        &mut self,
        timestamp: DateTime<Utc>,
        credentials: Vec<(CredentialWithMetadata, AttestationPresentation)>,
    ) -> StorageResult<()> {
        let issuance_event_id = Uuid::now_v7();

        let issuance_event = issuance_event::ActiveModel {
            id: Set(issuance_event_id),
            timestamp: Set(timestamp),
        };

        // Construct a vec of tuples of 1 `attestation` and 1 or more `attestation_copy` models to be inserted
        // into the database.
        let attestation_models = credentials
            .into_iter()
            .map(
                |(
                    CredentialWithMetadata {
                        copies,
                        contents:
                            CredentialContents {
                                attestation_type,
                                expires,
                                not_before,
                                ..
                            },
                        extended_attestation_types,
                        metadata,
                        issuer_registration,
                    },
                    attestation_presentation,
                )| {
                    let attestation_id = Uuid::now_v7();

                    let attestation_model = attestation::ActiveModel {
                        id: Set(attestation_id),
                        issuer_registration: Set(serde_json::to_value(issuer_registration)?),
                        attestation_type: Set(attestation_type),
                        attestation_format: Set(copies.format().into()),
                        expiration: Set(expires.map(Into::into)),
                        not_before: Set(not_before.map(Into::into)),
                        extended_types: Set(ExtendedTypesModel::new(extended_attestation_types)),
                        metadata: Set(metadata.into()),
                    };

                    let copy_models = create_attestation_copy_models(attestation_id, copies)?;

                    let issuance_event_attestation = issuance_event_attestation::ActiveModel {
                        id: Set(Uuid::now_v7()),
                        issuance_event_id: Set(issuance_event_id),
                        attestation_id: Set(Some(attestation_id)),
                        attestation_presentation: Set(serde_json::to_value(attestation_presentation)?),
                        renewed: Set(false),
                    };

                    Ok((attestation_model, copy_models, issuance_event_attestation))
                },
            )
            .collect::<Result<Vec<_>, StorageError>>()?;

        // Make two separate vecs out of the vec of tuples.
        let (attestation_models, copy_models, issuance_event_attestations): (Vec<_>, Vec<_>, Vec<_>) =
            itertools::MultiUnzip::multiunzip(attestation_models.into_iter());

        let transaction = self.database()?.connection().begin().await?;

        attestation::Entity::insert_many(attestation_models)
            .exec(&transaction)
            .await?;
        attestation_copy::Entity::insert_many(copy_models.into_iter().flatten())
            .exec(&transaction)
            .await?;
        issuance_event::Entity::insert(issuance_event)
            .exec(&transaction)
            .await?;
        issuance_event_attestation::Entity::insert_many(issuance_event_attestations)
            .exec(&transaction)
            .await?;

        transaction.commit().await?;

        Ok(())
    }

    async fn update_credentials(
        &mut self,
        timestamp: DateTime<Utc>,
        credentials: Vec<(CredentialWithMetadata, AttestationPresentation)>,
    ) -> StorageResult<()> {
        let issuance_event_id = Uuid::now_v7();

        let issuance_event = issuance_event::ActiveModel {
            id: Set(issuance_event_id),
            timestamp: Set(timestamp),
        };

        let transaction = self.database()?.connection().begin().await?;

        let mut issuance_event_attestations = Vec::with_capacity(credentials.len());

        for (credential, attestation_presentation) in credentials {
            let AttestationIdentity::Fixed { id: attestation_id } = attestation_presentation.identity else {
                return Err(StorageError::EventEphemeralIdentity);
            };

            let issuance_event_attestation = issuance_event_attestation::ActiveModel {
                id: Set(Uuid::now_v7()),
                issuance_event_id: Set(issuance_event_id),
                attestation_id: Set(Some(attestation_id)),
                attestation_presentation: Set(serde_json::to_value(attestation_presentation)?),
                renewed: Set(true),
            };
            issuance_event_attestations.push(issuance_event_attestation);

            attestation::Entity::update_many()
                .set(attestation::ActiveModel {
                    issuer_registration: Set(serde_json::to_value(credential.issuer_registration)?),
                    expiration: Set(credential.contents.expires.map(Into::into)),
                    not_before: Set(credential.contents.not_before.map(Into::into)),
                    extended_types: Set(ExtendedTypesModel::new(credential.extended_attestation_types)),
                    metadata: Set(credential.metadata.into()),
                    attestation_type: Set(credential.contents.attestation_type),
                    ..Default::default()
                })
                .filter(attestation::COLUMN.id.eq(attestation_id))
                .exec(&transaction)
                .await?;

            attestation_copy::Entity::delete_many()
                .filter(attestation_copy::COLUMN.attestation_id.eq(attestation_id))
                .exec(&transaction)
                .await?;

            attestation_copy::Entity::insert_many(create_attestation_copy_models(attestation_id, credential.copies)?)
                .exec(&transaction)
                .await?;
        }

        issuance_event::Entity::insert(issuance_event)
            .exec(&transaction)
            .await?;
        issuance_event_attestation::Entity::insert_many(issuance_event_attestations)
            .exec(&transaction)
            .await?;

        transaction.commit().await?;

        Ok(())
    }

    async fn increment_attestation_copies_usage_count(&mut self, attestation_copy_ids: Vec<Uuid>) -> StorageResult<()> {
        attestation_copy::Entity::update_many()
            .col_expr(
                attestation_copy::COLUMN.disclosure_count,
                Expr::col(attestation_copy::COLUMN.disclosure_count).add(1),
            )
            .filter(attestation_copy::COLUMN.id.is_in(attestation_copy_ids))
            .exec(self.database()?.connection())
            .await?;

        Ok(())
    }

    async fn has_any_attestations_with_credential_kinds(
        &self,
        credential_kinds: HashSet<CredentialKind>,
    ) -> StorageResult<bool> {
        // Requesting no credential kinds can never match an attestation, so skip querying the database entirely.
        if credential_kinds.is_empty() {
            return Ok(false);
        }

        let exists = attestation::Entity::find()
            .select_only()
            .expr(Expr::val(1))
            .filter(condition_for_credential_kinds(
                credential_kinds,
                AttestationTypeMatch::Exact,
            ))
            .limit(1)
            .into_tuple::<i8>()
            .one(self.database()?.connection())
            .await?
            .is_some();

        Ok(exists)
    }

    async fn has_any_attestations(&self) -> StorageResult<bool> {
        let exists = attestation::Entity::find()
            .select_only()
            .expr(Expr::val(1))
            .column(attestation::Column::Id)
            .limit(1)
            .into_tuple::<i8>()
            .one(self.database()?.connection())
            .await?
            .is_some();

        Ok(exists)
    }

    async fn fetch_unique_attestations(&self) -> StorageResult<Vec<StoredAttestationCopy>> {
        self.query_unique_attestations(None).await
    }

    async fn fetch_unique_attestations_by_credential_kinds(
        &self,
        credential_kinds: HashSet<CredentialKind>,
    ) -> StorageResult<Vec<StoredAttestationCopy>> {
        self.query_unique_attestations_by_credential_kinds(credential_kinds, AttestationTypeMatch::Exact, None)
            .await
    }

    async fn fetch_valid_unique_attestations_by_credential_kinds<T>(
        &self,
        credential_kinds: HashSet<CredentialKind>,
        time_generator: T,
    ) -> StorageResult<Vec<StoredAttestationCopy>>
    where
        T: Generator<DateTime<Utc>> + Send + Send + Sync + 'static,
    {
        let now = time_generator.generate();

        self.query_unique_attestations_by_credential_kinds(
            credential_kinds,
            AttestationTypeMatch::IncludingExtendedTypes,
            Some(
                Condition::all()
                    .add(
                        attestation_copy::COLUMN
                            .revocation_status
                            .is_in([
                                RevocationStatus::Valid.to_string(),
                                RevocationStatus::Undetermined.to_string(),
                                RevocationStatus::Revoked.to_string(),
                            ])
                            .or(attestation_copy::COLUMN.revocation_status.is_null()),
                    )
                    .add(
                        attestation::COLUMN
                            .not_before
                            .is_null()
                            .or(attestation::COLUMN.not_before.lte(now)),
                    )
                    .add(
                        attestation::COLUMN
                            .expiration
                            .is_null()
                            .or(attestation::COLUMN.expiration.gt(now)),
                    )
                    .into_condition(),
            ),
        )
        .await
    }

    async fn log_disclosure_event(
        &mut self,
        timestamp: DateTime<Utc>,
        proposed_attestation_presentations: Vec<AttestationPresentation>,
        organization: &Organization,
        status: DisclosureStatus,
        r#type: DisclosureType,
    ) -> StorageResult<()> {
        let transaction = self.database()?.connection().begin().await?;

        let event_id = Uuid::now_v7();

        let disclosure_event = disclosure_event::ActiveModel {
            id: Set(event_id),
            timestamp: Set(timestamp),
            organization: Set(serde_json::to_string(&organization)?),
            organization_id: Set(organization.identifier.to_string()),
            status: Set(status),
            r#type: Set(r#type.into()),
        };

        let disclosure_event_attestations = proposed_attestation_presentations
            .into_iter()
            .map(|attestation_presentation| {
                let attestation_id = match &attestation_presentation.identity {
                    AttestationIdentity::Ephemeral => None,
                    AttestationIdentity::Fixed { id } => Some(*id),
                }
                .ok_or(StorageError::EventEphemeralIdentity)?;

                Ok(disclosure_event_attestation::ActiveModel {
                    id: Set(Uuid::now_v7()),
                    disclosure_event_id: Set(event_id),
                    attestation_id: Set(Some(attestation_id)),
                    attestation_presentation: Set(serde_json::to_value(attestation_presentation)?),
                })
            })
            .collect::<Result<Vec<_>, StorageError>>()?;

        disclosure_event::Entity::insert(disclosure_event)
            .exec(&transaction)
            .await?;

        if !disclosure_event_attestations.is_empty() {
            disclosure_event_attestation::Entity::insert_many(disclosure_event_attestations)
                .exec(&transaction)
                .await?;
        }

        transaction.commit().await?;

        Ok(())
    }

    async fn fetch_wallet_events(&self) -> StorageResult<Vec<WalletEvent>> {
        let connection = self.database()?.connection();

        let fetch_issuance_events = issuance_event::Entity::find()
            .inner_join(issuance_event_attestation::Entity)
            .select_also(issuance_event_attestation::Entity)
            .order_by_desc(issuance_event::COLUMN.timestamp)
            .all(connection);

        let fetch_disclosure_events = disclosure_event::Entity::find()
            .left_join(disclosure_event_attestation::Entity)
            .select_also(disclosure_event_attestation::Entity)
            .order_by_desc(disclosure_event::COLUMN.timestamp)
            .all(connection);

        let fetch_deletion_events = deletion_event::Entity::find()
            .order_by_desc(deletion_event::COLUMN.timestamp)
            .all(connection);

        let (issuance_events, disclosure_events, deletion_events) =
            try_join!(fetch_issuance_events, fetch_disclosure_events, fetch_deletion_events)?;

        let issuance_events = issuance_events
            .into_iter()
            .map(|(event, att)|
                // Unwrap is safe here because of the inner join above
                (event, att.unwrap()))
            .collect_vec();

        Self::combine_events(issuance_events, disclosure_events, deletion_events)
    }

    async fn fetch_recent_wallet_events(&self) -> StorageResult<Vec<WalletEvent>> {
        let connection = self.database()?.connection();

        let fetch_issuance_events = issuance_event::Entity::find()
            .inner_join(issuance_event_attestation::Entity)
            .select_also(issuance_event_attestation::Entity)
            .filter(Self::newer_than_31_days(issuance_event::COLUMN.timestamp))
            .order_by_desc(issuance_event::COLUMN.timestamp)
            .all(connection);

        let fetch_disclosure_events = disclosure_event::Entity::find()
            .left_join(disclosure_event_attestation::Entity)
            .select_also(disclosure_event_attestation::Entity)
            .filter(Self::newer_than_31_days(disclosure_event::COLUMN.timestamp))
            .order_by_desc(disclosure_event::COLUMN.timestamp)
            .all(connection);

        let fetch_deletion_events = deletion_event::Entity::find()
            .order_by_desc(deletion_event::COLUMN.timestamp)
            .filter(Self::newer_than_31_days(deletion_event::COLUMN.timestamp))
            .all(connection);

        let (issuance_events, disclosure_events, deletion_events) =
            try_join!(fetch_issuance_events, fetch_disclosure_events, fetch_deletion_events)?;

        let issuance_events = issuance_events
            .into_iter()
            .map(|(event, att)|
                // Unwrap is safe here because of the inner join above
                (event, att.unwrap()))
            .collect_vec();

        Self::combine_events(issuance_events, disclosure_events, deletion_events)
    }

    async fn fetch_wallet_events_by_attestation_id(&self, attestation_id: Uuid) -> StorageResult<Vec<WalletEvent>> {
        let connection = self.database()?.connection();

        let fetch_issuance_events = issuance_event::Entity::find()
            .inner_join(issuance_event_attestation::Entity)
            .select_also(issuance_event_attestation::Entity)
            .filter(issuance_event_attestation::COLUMN.attestation_id.eq(attestation_id))
            .order_by_desc(issuance_event::COLUMN.timestamp)
            .all(connection);

        let fetch_disclosure_events = disclosure_event::Entity::find()
            .left_join(disclosure_event_attestation::Entity)
            .select_also(disclosure_event_attestation::Entity)
            .filter(disclosure_event_attestation::COLUMN.attestation_id.eq(attestation_id))
            .order_by_desc(disclosure_event::COLUMN.timestamp)
            .all(connection);

        let (issuance_events, disclosure_events) = try_join!(fetch_issuance_events, fetch_disclosure_events)?;

        let issuance_events = issuance_events
            .into_iter()
            .map(|(event, att)|
                // Unwrap is safe here because of the inner join above
                (event, att.unwrap()))
            .collect_vec();

        // Deletion events are not linked to a specific attestation, as that attestation has been deleted,
        // so we don't have any of those to pass.
        Self::combine_events(issuance_events, disclosure_events, vec![])
    }

    async fn did_share_data_with_relying_party(&self, organization: &Organization) -> StorageResult<bool> {
        let select_statement = Query::select()
            .column((disclosure_event::Entity, disclosure_event::COLUMN.id))
            .from(disclosure_event_attestation::Entity)
            .inner_join(
                disclosure_event::Entity,
                Expr::col((disclosure_event::Entity, disclosure_event::COLUMN.id)).eq(Expr::col((
                    disclosure_event_attestation::Entity,
                    disclosure_event_attestation::COLUMN.disclosure_event_id,
                ))),
            )
            .and_where(
                disclosure_event::COLUMN
                    .organization_id
                    .eq(organization.identifier.clone()),
            )
            .and_where(disclosure_event::COLUMN.status.eq(EventStatus::Success))
            .limit(1)
            .take();

        let exists_query = Query::select()
            .expr_as(Expr::exists(select_statement), Alias::new("organization_exists"))
            .to_owned();

        let exists_result = self.execute_query(exists_query).await?;
        let exists = exists_result
            .map(|result| result.try_get("", "organization_exists"))
            .transpose()?
            .unwrap_or(false);

        Ok(exists)
    }

    async fn fetch_all_revocation_info<T>(&self, time_generator: &T) -> StorageResult<Vec<RevocationInfo>>
    where
        T: Generator<DateTime<Utc>> + Send + Send + Sync + 'static,
    {
        let connection = self.database()?.connection();

        let now = time_generator.generate();

        let query = attestation_copy::Entity::find()
            .inner_join(attestation::Entity)
            .select_only()
            .column_as(attestation_copy::Column::Id, "attestation_copy_id")
            .column(attestation::Column::AttestationFormat)
            .column(attestation_copy::Column::StatusListUrl)
            .column(attestation_copy::Column::StatusListIndex)
            .filter(
                attestation_copy::COLUMN
                    .status_list_url
                    .is_not_null()
                    .and(attestation_copy::COLUMN.status_list_index.is_not_null())
                    .and(
                        attestation_copy::COLUMN
                            .revocation_status
                            .is_null()
                            .or(attestation_copy::COLUMN
                                .revocation_status
                                .ne(RevocationStatus::Revoked.to_string())),
                    )
                    .and(
                        attestation::COLUMN
                            .not_before
                            .is_null()
                            .or(attestation::COLUMN.not_before.lte(now)),
                    )
                    .and(
                        attestation::COLUMN
                            .expiration
                            .is_null()
                            .or(attestation::COLUMN.expiration.gt(now)),
                    ),
            )
            .into_model::<revocation_info::RevocationInfo>();

        let result = query.all(connection).await?;

        Ok(result.into_iter().map(Into::into).collect_vec())
    }

    async fn update_revocation_statuses(&self, updates: Vec<(Uuid, RevocationStatus)>) -> StorageResult<()> {
        if updates.is_empty() {
            return Ok(());
        }

        // Use a transaction for atomicity
        let tx = self.database()?.connection().begin().await?;

        // Batch updates by status to enable prepared statement reuse
        // Group: Valid -> [id1, id2, ...], Invalid -> [id3, id4, ...], etc.
        let mut updates_by_status: HashMap<String, Vec<Uuid>> = HashMap::new();
        for (id, status) in updates {
            updates_by_status.entry(status.to_string()).or_default().push(id);
        }

        // Execute one UPDATE per status value, but with multiple IDs
        // UPDATE attestation_copy SET revocation_status = ? WHERE id IN (?, ?, ...)
        for (status, ids) in updates_by_status {
            attestation_copy::Entity::update_many()
                .col_expr(attestation_copy::COLUMN.revocation_status, Expr::value(status))
                .filter(attestation_copy::COLUMN.id.is_in(ids))
                .exec(&tx)
                .await?;
        }

        tx.commit().await?;

        Ok(())
    }

    async fn fetch_credential_kind_and_key_identifiers_by_attestation_id(
        &self,
        attestation_id: Uuid,
    ) -> StorageResult<Option<(CredentialKind, Vec<String>)>> {
        let connection = self.database()?.connection();

        let Some((attestation_type, attestation_format)) = attestation::Entity::find_by_id(attestation_id)
            .select_only()
            .column(attestation::Column::AttestationType)
            .column(attestation::Column::AttestationFormat)
            .into_tuple::<(String, AttestationFormat)>()
            .one(connection)
            .await?
        else {
            return Ok(None);
        };

        let key_identifiers = attestation_copy::Entity::find()
            .select_only()
            .column(attestation_copy::Column::KeyIdentifier)
            .filter(attestation_copy::COLUMN.attestation_id.eq(attestation_id))
            .into_tuple()
            .all(connection)
            .await?;

        Ok(Some((
            CredentialKind::new(attestation_format.into(), attestation_type),
            key_identifiers,
        )))
    }

    async fn delete_attestation(&mut self, timestamp: DateTime<Utc>, attestation_id: Uuid) -> StorageResult<()> {
        let tx = self.database()?.connection().begin().await?;

        let Some(attestation_presentation) = issuance_event_attestation::Entity::find()
            .select_only()
            .column(issuance_event_attestation::Column::AttestationPresentation)
            .filter(issuance_event_attestation::COLUMN.attestation_id.eq(attestation_id))
            .order_by_desc(issuance_event_attestation::COLUMN.id)
            .into_tuple::<serde_json::Value>()
            .one(&tx)
            .await?
        else {
            // If we get None here, no rows were returned. That means no `issuance_event_attestation` row
            // for the specified `attestation_id` exists. Since those are always inserted together with the
            // actual corresponding attestation, that means the attestation itself doesn't exist; we're
            // attempting to delete an attestation that doesn't exist.
            // We just return here, to mirror the behaviour of DELETE statements in such cases: do nothing.
            return Ok(());
        };

        deletion_event::Entity::insert(deletion_event::ActiveModel {
            id: Set(Uuid::now_v7()),
            timestamp: Set(timestamp),
            attestation_presentation: Set(attestation_presentation),
        })
        .exec(&tx)
        .await?;

        attestation_copy::Entity::delete_many()
            .filter(attestation_copy::COLUMN.attestation_id.eq(attestation_id))
            .exec(&tx)
            .await?;

        attestation::Entity::delete_by_id(attestation_id).exec(&tx).await?;

        // Leave the history events of the deleted attestations in place.
        // Their `attestation_id` is set to NULL automatically by the foreign key action.

        tx.commit().await?;

        Ok(())
    }
}

fn create_attestation_copy_models(
    attestation_id: Uuid,
    copies: IssuedCredentialCopies,
) -> StorageResult<VecNonEmpty<attestation_copy::ActiveModel>> {
    match copies {
        IssuedCredentialCopies::Mdoc(mdocs) => mdocs
            .into_nonempty_iter()
            .map(|MdocCopy { key_identifier, mdoc }| {
                let (mso, issuer_signed) = mdoc.into_components();

                let attestation_bytes: Vec<u8> = cbor_serialize(&issuer_signed)?;

                let (status_uri, status_index) = match mso.status {
                    Some(MdocStatus::StatusList(claim)) => (Some(claim.uri.into()), Some(claim.idx)),
                    // `identifier_list` status not supported so no status list reference is stored (PVW-6106)
                    Some(MdocStatus::IdentifierList(_)) | None => (None, None),
                };

                Ok((status_uri, status_index, key_identifier, attestation_bytes))
            })
            .collect::<Result<VecNonEmpty<_>, StorageError>>()?,
        IssuedCredentialCopies::SdJwt(sd_jwts) => sd_jwts
            .into_nonempty_iter()
            .map(|SdJwtCopy { key_identifier, sd_jwt }| {
                let attestation_bytes = sd_jwt.to_string().into_bytes();

                let (status_uri, status_index) = match sd_jwt.into_sd_jwt().into_claims().status {
                    Some(StatusClaim::StatusList(claim)) => (Some(claim.uri.into()), Some(claim.idx)),
                    None => (None, None),
                };

                Ok((status_uri, status_index, key_identifier, attestation_bytes))
            })
            .collect::<Result<VecNonEmpty<_>, StorageError>>()?,
    }
    .into_nonempty_iter()
    .map(|(status_uri, status_index, key_identifier, attestation_bytes)| {
        let model = attestation_copy::ActiveModel {
            id: Set(Uuid::now_v7()),
            disclosure_count: Set(0),
            attestation_id: Set(attestation_id),
            key_identifier: Set(key_identifier),
            status_list_url: Set(status_uri),
            status_list_index: Set(status_index),
            revocation_status: Set(None),
            attestation: Set(CompressedBlob::new(&attestation_bytes)?),
        };

        Ok(model)
    })
    .collect::<Result<_, _>>()
}

fn determine_revocation_status(revocation_statuses: &[Option<RevocationStatus>]) -> Option<RevocationStatus> {
    let mut has_valid = false;
    let mut has_invalid = false;
    let mut has_undetermined = false;
    let mut has_any_checked = false;

    for status in revocation_statuses {
        match status {
            Some(RevocationStatus::Valid) => {
                has_valid = true;
                has_any_checked = true;
            }
            Some(RevocationStatus::Revoked) => {
                has_invalid = true;
                has_any_checked = true;
            }
            Some(RevocationStatus::Undetermined) => {
                has_undetermined = true;
                has_any_checked = true;
            }
            Some(RevocationStatus::Corrupted) => {
                // Corrupted copy, but still counts as checked
                has_any_checked = true;
            }
            None => {
                // Status not yet checked, ignore it completely
                continue;
            }
        }
    }

    // If no statuses have been checked at all, return None
    if !has_any_checked {
        return None;
    }

    // Apply rules in order of priority:
    // 1. Valid if one copy is Valid
    if has_valid {
        return Some(RevocationStatus::Valid);
    }

    // 2. Invalid if one copy is Invalid and no copy is Valid
    if has_invalid {
        return Some(RevocationStatus::Revoked);
    }

    // 3. Undetermined if one copy is Undetermined and no copy is Valid | Invalid
    if has_undetermined {
        return Some(RevocationStatus::Undetermined);
    }

    // 4. Corrupted if all checked copies are Corrupted
    Some(RevocationStatus::Corrupted)
}

#[cfg(any(test, feature = "test"))]
pub mod test_storage {
    use std::borrow::Cow;
    use std::path::PathBuf;

    use crypto::utils::random_string;
    use platform_support::hw_keystore::mock::MockHardwareEncryptionKey;

    use crate::storage::DatabaseStorage;
    use crate::storage::database::Database;
    use crate::storage::database::SqliteUrl;
    use crate::storage::database_storage::OpenDatabaseStorage;
    use crate::storage::sql_cipher_key::SqlCipherKey;

    pub type MockHardwareDatabaseStorage = DatabaseStorage<MockHardwareEncryptionKey>;

    impl MockHardwareDatabaseStorage {
        pub async fn open_in_memory() -> Self {
            let database_name = "open_test_database_storage";

            let mut storage =
                DatabaseStorage::<MockHardwareEncryptionKey>::new(Cow::Borrowed(database_name), "storage_path".into());

            // Create a test database, override the database field on Storage.
            let key = SqlCipherKey::new_random_with_salt();
            let database = Database::open(SqliteUrl::InMemory, key)
                .await
                .expect("Could not open in-memory database");

            // Detach a connection from the pool and keep it open for as long as the storage is
            // open. A `sqlite::memory:` database is a shared-cache database that SQLite destroys the
            // instant no connection remains open, so without this anchor the database (and its
            // migrated tables) would be wiped whenever the pool closes or replaces its connection —
            // for example when a query is cancelled — surfacing as spurious "no such table" errors.
            let in_memory_anchor = database
                .sqlite_connection_pool()
                .acquire()
                .await
                .expect("Could not acquire in-memory anchor connection")
                .detach();

            // Create an encryption key for the key file, which is not actually used,
            // but still needs to be present.
            let key_file_key = MockHardwareEncryptionKey::new_random(String::from(database_name));

            storage.open_database = OpenDatabaseStorage {
                database,
                key_file_key,
                _in_memory_anchor: Some(in_memory_anchor),
            }
            .into();

            storage
        }

        pub async fn open_file(path: PathBuf) -> Self {
            let database_name = random_string(8);
            let mut storage = DatabaseStorage::<MockHardwareEncryptionKey>::new(Cow::Owned(database_name), path);
            let open_database = storage.open_encrypted_database().await.unwrap();
            storage.open_database = Some(open_database);
            storage
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::assert_matches;
    use std::sync::LazyLock;

    use attestation_data::credential_payload::CredentialPayload;
    use attestation_data::validity::ValidityWindow;
    use attestation_types::credential_format::Format;
    use attestation_types::pid_constants::pid_attestation_type;
    use chrono::Days;
    use chrono::Duration;
    use chrono::TimeZone;
    use chrono::Utc;
    use crypto::keys::PublicKeyRef;
    use crypto::mock_remote::MockRemoteEcdsaKey;
    use crypto::server_keys::KeyPair;
    use crypto::server_keys::generate::Ca;
    use crypto::utils::random_bytes;
    use crypto::utils::random_string;
    use itertools::Itertools;
    use mdoc::IdentifierListInfo;
    use mdoc::holder::Mdoc;
    use openid4vc::metadata::issuer_metadata::CredentialMetadata;
    use openid4vc::metadata::issuer_metadata::FormatCredentialMetadata;
    use openid4vc::metadata::issuer_metadata::Logo;
    use openid4vc::wallet_issuance::credential::IssuedCredentialCopies;
    use openid4vc::wallet_issuance::credential::IssuedCredentialMetadata;
    use openid4vc::wallet_issuance::credential::SdJwtCopy;
    use openid4vc::wallet_issuance::issuer_registration::IssuerRegistration;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::Generate;
    use platform_support::hw_keystore::mock::MockHardwareEncryptionKey;
    use platform_support::utils::PlatformUtilities;
    use platform_support::utils::mock::MockHardwareUtilities;
    use rstest::rstest;
    use sd_jwt::builder::SignedSdJwt;
    use sd_jwt_vc_metadata::NormalizedTypeMetadata;
    use sd_jwt_vc_metadata::TypeMetadata;
    use sd_jwt_vc_metadata::TypeMetadataDocuments;
    use sd_jwt_vc_metadata::VerifiedTypeMetadataDocuments;
    use serde::Deserialize;
    use serde::Serialize;
    use test_storage::MockHardwareDatabaseStorage;
    use tokio::fs;
    use utils::generator::mock::MockTimeGenerator;
    use utils::vec_nonempty;
    use wallet_account::RevocationCode;

    use super::*;
    use crate::attestation::AttestationValidity;
    use crate::attestation::mock::EmptyPresentationConfig;
    use crate::storage::data::RegistrationData;
    use crate::wallet::test::decoded_sd_jwt_from_credential_payload;
    use crate::wallet::test::mdoc_from_credential_payload;
    use crate::wallet::test::nl_pid_mdoc_credential_metadata_example;

    static ISSUER_KEY: LazyLock<KeyPair> = LazyLock::new(|| {
        let issuer_ca = Ca::generate_issuer_mock_ca().unwrap();

        issuer_ca.generate_issuer_mock().unwrap()
    });

    /// A mock mdoc is never deserialized, so it contains `ProtectedHeader { original_data: None, .. }`. When an
    /// mdoc is serialized, stored, fetched, and then deserialized again, it will contain
    /// `ProtectedHeader { original_data: Some(..), .. }`, so a direct equality check against the original value
    /// would fail. Round-tripping through `cbor_(de)serialize` up front fixes that.
    fn round_trip_mdoc(mdoc: &Mdoc) -> Mdoc {
        let issuer_signed = cbor_deserialize(cbor_serialize(mdoc.issuer_signed()).unwrap().as_slice()).unwrap();
        Mdoc::dangerous_parse_unverified(issuer_signed).unwrap()
    }

    #[test]
    fn test_key_file_alias_for_name() {
        assert_eq!(key_file_alias_for_name("test_database"), "test_database_db");
    }

    #[tokio::test]
    async fn test_database_open_encrypted_database_and_clear() {
        let name = "test_open_encrypted_database";

        let mut storage = DatabaseStorage::<MockHardwareEncryptionKey>::new(
            Cow::Borrowed(name),
            MockHardwareUtilities::storage_path().await.unwrap(),
        );

        let key_file_alias = key_file_alias_for_name(name);
        let key_file_identifier = key_identifier_for_key_file(&key_file_alias);
        let database_path = storage.database_path_for_name();

        // Make sure we start with a clean slate.
        _ = key_file::delete_key_file(&storage.storage_path, &key_file_alias).await;
        _ = fs::remove_file(database_path).await;

        // The key file encryption key should be absent.
        assert!(!MockHardwareEncryptionKey::identifier_exists(&key_file_identifier));

        // Open the encrypted database.
        let open_database = storage
            .open_encrypted_database()
            .await
            .expect("Could not open encrypted database");

        // The database should have opened a file at the expected path.
        let database_path = match open_database.database.url {
            SqliteUrl::File(ref path) => path.clone(),
            _ => panic!("Unexpected database URL"),
        };
        assert!(
            database_path
                .to_str()
                .unwrap()
                .contains("test_open_encrypted_database.db")
        );
        assert!(fs::try_exists(&database_path).await.unwrap());

        // The key file encryption key should be present.
        assert!(MockHardwareEncryptionKey::identifier_exists(&key_file_identifier));

        // Set the open database on the `DatabaseStorage` instance, then drop the storage.
        // Both the database file and the encryption key should still exist.
        storage.open_database = open_database.into();
        drop(storage);
        assert!(fs::try_exists(&database_path).await.unwrap());
        assert!(MockHardwareEncryptionKey::identifier_exists(&key_file_identifier));

        // Re-open the encrypted database, set it on the `DatabaseStorage`
        // instance and then call clear on it in order to delete the database.
        let mut storage = DatabaseStorage::<MockHardwareEncryptionKey>::new(
            Cow::Borrowed(name),
            MockHardwareUtilities::storage_path().await.unwrap(),
        );
        storage.open_database = storage
            .open_encrypted_database()
            .await
            .expect("Could not open encrypted database")
            .into();
        storage.clear().await;

        // The database file should be gone and the key file encryption key should be absent.
        assert!(!fs::try_exists(&database_path).await.unwrap());
        assert!(!MockHardwareEncryptionKey::identifier_exists(&key_file_identifier));
    }

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct TestData {
        data: String,
    }

    impl KeyedData for TestData {
        const KEY: &'static str = "test";
    }

    #[tokio::test]
    async fn test_export_import() {
        let test = TestData {
            data: "Hello World!".to_string(),
        };

        let initial_registration = RegistrationData {
            attested_key_identifier: random_string(16),
            pin_salt: random_bytes(8).into(),
            wallet_id: String::from("wallet123"),
            wallet_certificate: "this.isa.jwt".parse().unwrap(),
            revocation_code: RevocationCode::new_random(),
        };

        let exported_registration = RegistrationData {
            attested_key_identifier: random_string(16),
            pin_salt: random_bytes(8).into(),
            wallet_id: String::from("wallet456"),
            wallet_certificate: "this.isa.jwt".parse().unwrap(),
            revocation_code: RevocationCode::new_random(),
        };

        // Export via block to have everything dropped
        let transfer = {
            let tempdir = tempfile::tempdir().unwrap();
            let mut storage = DatabaseStorage::open_file(tempdir.path().to_path_buf()).await;

            storage.insert_data(&test).await.unwrap();
            storage.insert_data(&exported_registration).await.unwrap();
            storage.export().await.unwrap()
        };

        // Import via new storage with new key
        let tempdir = tempfile::tempdir().unwrap();
        let mut storage = DatabaseStorage::open_file(tempdir.path().to_path_buf()).await;

        storage.insert_data(&initial_registration).await.unwrap();
        let prepared_file = storage.prepare_import(transfer).await.unwrap();
        storage.commit_import(prepared_file).await.unwrap();
        let imported_test_data: Option<TestData> = storage.fetch_data().await.unwrap();
        let imported_registration_data: Option<RegistrationData> = storage.fetch_data().await.unwrap();

        assert_eq!(Some(test), imported_test_data);
        assert_eq!(String::from("wallet123"), imported_registration_data.unwrap().wallet_id);
    }

    // Regression test for the in-memory storage teardown bug seen in the integration tests
    // (`no such table: keyed_data` during registration). In that flow the pool discarded its only
    // connection — e.g. when the background revocation task was aborted mid-query — which, for a
    // `sqlite::memory:` shared-cache database, destroyed the whole database. `open_in_memory` keeps
    // an anchor connection open to prevent this.
    //
    // Rather than reproducing the cancellation race (slow and probabilistic), this deterministically
    // closes the pool's own connection, driving the pool to zero connections, and asserts the data
    // is still there afterwards — which only holds because of the anchor.
    #[tokio::test]
    async fn test_in_memory_storage_survives_pool_connection_loss() {
        use sea_orm::sqlx::Connection;

        let registration = RegistrationData {
            attested_key_identifier: "key_id".to_string(),
            pin_salt: vec![1, 2, 3, 4].into(),
            wallet_id: "wallet_123".to_string(),
            wallet_certificate: "this.isa.jwt".parse().unwrap(),
            revocation_code: RevocationCode::new_random(),
        };

        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        // Detach and close the pool's connection, dropping the pool to zero connections. Without the
        // anchor connection this destroys the shared-cache in-memory database.
        storage
            .database()
            .unwrap()
            .sqlite_connection_pool()
            .acquire()
            .await
            .expect("could not acquire pooled connection")
            .detach()
            .close()
            .await
            .expect("could not close pooled connection");

        // The pool opens a fresh connection for this write; it must still find the migrated table.
        storage
            .insert_data(&registration)
            .await
            .expect("registration insert must survive the pool losing its connection");
    }

    #[tokio::test]
    async fn test_database_keyed_storage() {
        let registration = RegistrationData {
            attested_key_identifier: "key_id".to_string(),
            pin_salt: vec![1, 2, 3, 4].into(),
            wallet_id: "wallet_123".to_string(),
            wallet_certificate: "this.isa.jwt".parse().unwrap(),
            revocation_code: RevocationCode::new_random(),
        };

        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        // State should be Opened.
        let state = storage.state().await.unwrap();
        assert!(matches!(state, StorageState::Opened));

        // Try to fetch the registration, none should be there.
        let no_registration = storage
            .fetch_data::<RegistrationData>()
            .await
            .expect("Could not get registration");

        assert!(no_registration.is_none());

        // Save the registration and fetch it again.
        storage
            .insert_data(&registration)
            .await
            .expect("Could not save registration");

        let fetched_registration = storage
            .fetch_data::<RegistrationData>()
            .await
            .expect("Could not get registration");

        assert!(fetched_registration.is_some());
        let fetched_registration = fetched_registration.unwrap();
        assert_eq!(fetched_registration.pin_salt.as_ref(), registration.pin_salt.as_ref());
        assert_eq!(fetched_registration.wallet_certificate, registration.wallet_certificate);

        // Save the registration again, should result in an error.
        let save_result = storage.insert_data(&registration).await;
        assert!(save_result.is_err());

        // Upsert registration
        let new_salt = random_bytes(64);
        let updated_registration = RegistrationData {
            attested_key_identifier: "key_id".to_string(),
            pin_salt: new_salt.into(),
            wallet_id: registration.wallet_id.clone(),
            wallet_certificate: registration.wallet_certificate.clone(),
            revocation_code: RevocationCode::new_random(),
        };
        storage
            .upsert_data(&updated_registration)
            .await
            .expect("Could not update registration");

        let fetched_after_update_registration = storage
            .fetch_data::<RegistrationData>()
            .await
            .expect("Could not get registration");
        assert!(fetched_after_update_registration.is_some());
        let fetched_after_update_registration = fetched_after_update_registration.unwrap();
        assert_eq!(
            fetched_after_update_registration.pin_salt.as_ref(),
            updated_registration.pin_salt.as_ref(),
        );
        assert_eq!(
            fetched_after_update_registration.wallet_certificate,
            registration.wallet_certificate
        );

        // Delete registration
        storage
            .delete_data::<RegistrationData>()
            .await
            .expect("Could not delete registration");
        let no_registration = storage
            .fetch_data::<RegistrationData>()
            .await
            .expect("Could not get registration");
        assert!(no_registration.is_none());

        // Clear database, state should be uninitialized.
        storage.clear().await;

        let state = storage.state().await.unwrap();
        assert!(matches!(state, StorageState::Uninitialized));

        // Open the database again and test if upsert stores new data.
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;
        storage
            .upsert_data(&registration)
            .await
            .expect("Could not upsert registration");

        let fetched_registration = storage
            .fetch_data::<RegistrationData>()
            .await
            .expect("Could not get registration");

        assert!(fetched_registration.is_some());
        let fetched_registration = fetched_registration.unwrap();
        assert_eq!(fetched_registration.pin_salt.as_ref(), registration.pin_salt.as_ref());
    }

    /// Converts a set of attestation types that are all requested in the same format to a set of [`CredentialKind`]s.
    fn credential_kinds(attestation_types: &HashSet<String>, format: Format) -> HashSet<CredentialKind> {
        attestation_types
            .iter()
            .map(|attestation_type| CredentialKind::new(format, attestation_type.to_owned()))
            .collect()
    }

    async fn has_any_pid_attestations(storage: &MockHardwareDatabaseStorage, format: Format) -> bool {
        storage
            .has_any_attestations_with_credential_kinds(HashSet::from([CredentialKind::new(
                format,
                pid_attestation_type(format).to_owned(),
            )]))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn test_mdoc_storage() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        // State should be Opened.
        let state = storage.state().await.unwrap();
        assert!(matches!(state, StorageState::Opened));

        let mdoc = Mdoc::new_mock().await;
        let mdoc = round_trip_mdoc(&mdoc);

        let mdoc_copy = MdocCopy {
            key_identifier: "mdoc_key_id".to_string(),
            mdoc: mdoc.clone(),
        };
        let issued_mdoc_copies =
            IssuedCredentialCopies::Mdoc(vec_nonempty![mdoc_copy.clone(), mdoc_copy.clone(), mdoc_copy]);

        let credential_metadata = nl_pid_mdoc_credential_metadata_example();

        assert!(!has_any_pid_attestations(&storage, Format::MsoMdoc).await);
        assert!(!storage.has_any_attestations().await.unwrap());

        let issuer_registration = IssuerRegistration::new_mock();

        // Insert mdocs
        storage
            .insert_credentials(
                Utc::now(),
                vec![(
                    CredentialWithMetadata::new(
                        issued_mdoc_copies,
                        CredentialContents::from_mdoc(mdoc.clone()).unwrap(),
                        Vec::<String>::new(),
                        IssuedCredentialMetadata::CredentialMetadata(FormatCredentialMetadata::MsoMdoc(
                            credential_metadata.clone(),
                        )),
                        issuer_registration.clone(),
                    ),
                    AttestationPresentation::new_mock(),
                )],
            )
            .await
            .expect("Could not insert attestations");

        assert!(has_any_pid_attestations(&storage, Format::MsoMdoc).await);
        // The PID is stored in the mdoc format, so it should not be found when the SD-JWT format is requested.
        assert!(!has_any_pid_attestations(&storage, Format::SdJwt).await);
        assert!(storage.has_any_attestations().await.unwrap());

        let fetched_unique = storage
            .fetch_unique_attestations()
            .await
            .expect("Could not fetch unique attestations");

        // Only one unique `AttestationCopy` should be returned and it should match all copies.
        assert_eq!(fetched_unique.len(), 1);
        let attestation_copy1 = fetched_unique.first().unwrap();
        assert_eq!(
            serde_json::to_value(&attestation_copy1.issuer_registration).unwrap(),
            serde_json::to_value(&issuer_registration).unwrap(),
        );

        assert_matches!(
            &attestation_copy1.attestation,
            WithKeyIdentifier {
                data: StoredAttestation::MsoMdoc(stored),
                key_identifier,
            } if key_identifier == "mdoc_key_id" && *stored == mdoc
        );
        assert_eq!(
            attestation_copy1.metadata,
            StoredAttestationMetadata::CredentialMetadata(FormatCredentialMetadata::MsoMdoc(
                credential_metadata.clone()
            ))
        );

        // Only one unique `AttestationCopy` should be returned when querying
        // the attestation type, but not when the queried format is SD-JWT.
        let attestation_types = HashSet::from([mdoc.doc_type().to_owned()]);
        let attestation_types_and_formats =
            HashSet::from([CredentialKind::new(Format::MsoMdoc, mdoc.doc_type().to_owned())]);

        let fetched_unique_any = storage
            .fetch_unique_attestations_by_credential_kinds(attestation_types_and_formats)
            .await
            .expect("Could not fetch unique attestations by types");

        let fetched_unique_mdoc = storage
            .fetch_valid_unique_attestations_by_credential_kinds(
                credential_kinds(&attestation_types, Format::MsoMdoc),
                MockTimeGenerator::default(),
            )
            .await
            .expect("Could not fetch unique attestations by types and format");

        let fetched_unique_sd_jwt = storage
            .fetch_valid_unique_attestations_by_credential_kinds(
                credential_kinds(&attestation_types, Format::SdJwt),
                MockTimeGenerator::default(),
            )
            .await
            .expect("Could not fetch unique attestations by types and format");

        let fetched_unique_other = storage
            .fetch_valid_unique_attestations_by_credential_kinds(
                credential_kinds(&HashSet::from(["other".to_owned()]), Format::MsoMdoc),
                MockTimeGenerator::default(),
            )
            .await
            .expect("Could not fetch unique attestations by types and format");

        assert_eq!(fetched_unique_any.len(), 1);
        assert_matches!(
            &fetched_unique_any.first().unwrap().attestation,
            WithKeyIdentifier {
                data: StoredAttestation::MsoMdoc(stored),
                key_identifier,
            } if key_identifier == "mdoc_key_id" && *stored == mdoc
        );
        assert_eq!(fetched_unique_mdoc.len(), 1);
        assert_matches!(
            &fetched_unique_mdoc.first().unwrap().attestation,
            WithKeyIdentifier {
                data: StoredAttestation::MsoMdoc(stored),
                key_identifier,
            } if key_identifier == "mdoc_key_id" && *stored == mdoc
        );
        assert!(fetched_unique_sd_jwt.is_empty());
        assert!(fetched_unique_other.is_empty());

        // Should not return not yet valid attestations.
        let fetched = storage
            .fetch_valid_unique_attestations_by_credential_kinds(
                credential_kinds(&attestation_types, Format::MsoMdoc),
                MockTimeGenerator::new(Utc.timestamp_nanos(0)),
            )
            .await
            .expect("Could not fetch unique attestations by types and format");
        assert!(fetched.is_empty());

        // Should not return expired attestations.
        let fetched = storage
            .fetch_valid_unique_attestations_by_credential_kinds(
                credential_kinds(&attestation_types, Format::MsoMdoc),
                MockTimeGenerator::new(Utc::now() + Days::new(366)),
            )
            .await
            .expect("Could not fetch unique attestations by types and format");
        assert!(fetched.is_empty());

        // Increment the usage count for this attestation copy.
        storage
            .increment_attestation_copies_usage_count(vec![attestation_copy1.attestation_copy_id])
            .await
            .expect("Could not increment usage count for attestation copy");

        // Fetch unique attestations
        let fetched_unique_attestation_type = storage
            .fetch_unique_attestations()
            .await
            .expect("Could not fetch unique attestations");

        // One matching `AttestationCopy` should be returned and it should be a different copy than the fist one.
        assert_eq!(fetched_unique_attestation_type.len(), 1);
        let attestation_copy2 = fetched_unique_attestation_type.first().unwrap();
        assert_matches!(
            &attestation_copy2.attestation,
            WithKeyIdentifier {
                data: StoredAttestation::MsoMdoc(stored),
                key_identifier,
            } if key_identifier == "mdoc_key_id" && *stored == mdoc
        );
        assert_eq!(
            attestation_copy2.metadata,
            StoredAttestationMetadata::CredentialMetadata(FormatCredentialMetadata::MsoMdoc(credential_metadata))
        );
        assert_ne!(
            attestation_copy1.attestation_copy_id,
            attestation_copy2.attestation_copy_id
        );

        // Increment the usage count for this mdoc.
        storage
            .increment_attestation_copies_usage_count(vec![attestation_copy2.attestation_copy_id])
            .await
            .expect("Could not increment usage count for attestation copy");

        // Fetch unique attestations twice, which should result in exactly the same
        // copy, since it is the last one that has a `usage_count` of 0.
        let fetched_unique_remaining1 = storage
            .fetch_unique_attestations()
            .await
            .expect("Could not fetch unique attestations");
        let fetched_unique_remaining2 = storage
            .fetch_unique_attestations()
            .await
            .expect("Could not fetch unique attestations");

        // Test that the copy identifiers are the same and that they
        // are different from the other two attestation copy identifiers.
        assert_eq!(fetched_unique_remaining1.len(), 1);
        let remaning_attestation_copy_id1 = fetched_unique_remaining1.first().unwrap().attestation_copy_id;
        assert_eq!(fetched_unique_remaining2.len(), 1);
        let remaning_attestation_copy_id2 = fetched_unique_remaining2.first().unwrap().attestation_copy_id;

        assert_eq!(remaning_attestation_copy_id1, remaning_attestation_copy_id2);
        assert_ne!(attestation_copy1.attestation_copy_id, remaning_attestation_copy_id1);
        assert_ne!(attestation_copy2.attestation_copy_id, remaning_attestation_copy_id1);

        // Test that fetching extended VCTs does not return anything, as this should only work for SD-JWT.
        let extended_vcts = HashSet::from([String::from("non_existing_attestation_type")]);

        let fetched_unique = storage
            .fetch_valid_unique_attestations_by_credential_kinds(
                credential_kinds(&extended_vcts, Format::MsoMdoc),
                MockTimeGenerator::default(),
            )
            .await
            .expect("Could not fetch unique attestations by types and format");

        assert!(fetched_unique.is_empty());

        // Fetching extended VCTs by credential kind should not return anything either, as that matches the attestation
        // type exactly.
        let fetched_unique = storage
            .fetch_unique_attestations_by_credential_kinds(credential_kinds(&extended_vcts, Format::MsoMdoc))
            .await
            .expect("Could not fetch unique attestations by types");

        assert!(fetched_unique.is_empty());
    }

    /// Store an mdoc whose Credential Metadata display includes a logo that refers to an external resource. The
    /// wallet does not support fetching external images, so storing and presenting it should succeed, but the logo
    /// should not be shown.
    #[tokio::test]
    async fn test_mdoc_storage_with_external_logo() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        let (credential_payload, holder_key) = CredentialPayload::nl_pid_mdoc_example(&MockTimeGenerator::default());
        let mdoc = mdoc_from_credential_payload(credential_payload.contents, &ISSUER_KEY, &holder_key);
        let mdoc = round_trip_mdoc(&mdoc);

        let mut credential_metadata = nl_pid_mdoc_credential_metadata_example();

        // Set the logo to an external URI, so the wallet should remove it from the display metadata when presenting.
        let display = credential_metadata.display.as_mut().unwrap().iter_mut().next().unwrap();
        display.logo = Some(Logo {
            uri: "https://example.com/logo.png".parse().unwrap(),
            alt_text: Some("a logo".to_owned()),
        });

        storage
            .insert_credentials(
                Utc::now(),
                vec![(
                    CredentialWithMetadata::new(
                        IssuedCredentialCopies::Mdoc(vec_nonempty![MdocCopy {
                            key_identifier: "mdoc_key_id".to_owned(),
                            mdoc: mdoc.clone(),
                        }]),
                        CredentialContents {
                            expires: None,
                            not_before: None,
                            ..CredentialContents::from_mdoc(mdoc).unwrap()
                        },
                        Vec::<String>::new(),
                        IssuedCredentialMetadata::CredentialMetadata(FormatCredentialMetadata::MsoMdoc(
                            credential_metadata,
                        )),
                        IssuerRegistration::new_mock(),
                    ),
                    AttestationPresentation::new_mock(),
                )],
            )
            .await
            .expect("could not insert attestation with an externally hosted logo");

        let fetched_unique = storage
            .fetch_unique_attestations()
            .await
            .expect("could not fetch unique attestations");
        assert_eq!(fetched_unique.len(), 1);

        let presentation = fetched_unique
            .into_iter()
            .next()
            .unwrap()
            .into_attestation_presentation(&EmptyPresentationConfig);
        let display = presentation
            .display_metadata
            .into_iter()
            .next()
            .expect("display should contain one entry");

        // The logo was the only rendering property present, so no rendering info should be shown at all.
        assert!(display.rendering.is_none());
    }

    #[tokio::test]
    async fn test_mdoc_storage_with_identifier_list_status() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let key = MockRemoteEcdsaKey::new("mdoc_key".to_owned(), SigningKey::generate());
        let status = MdocStatus::IdentifierList(IdentifierListInfo {
            id: hex::decode("cccc").unwrap(),
            uri: "https://example.com/identifierlists/1".parse().unwrap(),
            certificate: None,
        });
        let mdoc = Mdoc::new_mock_with_ca_key_and_status(&ca, &key, Some(status)).await;

        let issuer_signed = cbor_deserialize(cbor_serialize(mdoc.issuer_signed()).unwrap().as_slice()).unwrap();
        let mdoc = Mdoc::dangerous_parse_unverified(issuer_signed).unwrap();

        storage
            .insert_credentials(
                Utc::now(),
                vec![(
                    CredentialWithMetadata::new(
                        IssuedCredentialCopies::Mdoc(vec_nonempty![MdocCopy {
                            key_identifier: "mdoc_key_id".to_owned(),
                            mdoc: mdoc.clone(),
                        }]),
                        CredentialContents::from_mdoc(mdoc).unwrap(),
                        std::iter::empty::<String>(),
                        IssuedCredentialMetadata::CredentialMetadata(FormatCredentialMetadata::MsoMdoc(
                            nl_pid_mdoc_credential_metadata_example(),
                        )),
                        IssuerRegistration::new_mock(),
                    ),
                    AttestationPresentation::new_mock(),
                )],
            )
            .await
            .expect("could not insert attestation with an identifier list status");

        let fetched_unique = storage
            .fetch_unique_attestations()
            .await
            .expect("could not fetch unique attestations");
        assert_eq!(fetched_unique.len(), 1);

        let stored_copy = attestation_copy::Entity::find()
            .one(storage.database().unwrap().connection())
            .await
            .unwrap()
            .expect("attestation copy should have been stored");
        assert_eq!(stored_copy.status_list_url, None);
        assert_eq!(stored_copy.status_list_index, None);
    }

    #[tokio::test]
    async fn test_fetch_unique_attestations_by_credential_kinds_respects_format() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        let mdoc = Mdoc::new_mock().await;
        let mdoc = round_trip_mdoc(&mdoc);

        let attestation_type = mdoc.doc_type().to_string();
        let contents = CredentialContents {
            expires: None,
            not_before: None,
            ..CredentialContents::from_mdoc(mdoc.clone()).unwrap()
        };

        storage
            .insert_credentials(
                Utc::now(),
                vec![(
                    CredentialWithMetadata::new(
                        IssuedCredentialCopies::Mdoc(vec_nonempty![MdocCopy {
                            key_identifier: "mdoc_key_id".to_string(),
                            mdoc
                        }]),
                        contents,
                        Vec::<String>::new(),
                        IssuedCredentialMetadata::CredentialMetadata(FormatCredentialMetadata::MsoMdoc(
                            nl_pid_mdoc_credential_metadata_example(),
                        )),
                        IssuerRegistration::new_mock(),
                    ),
                    AttestationPresentation::new_mock(),
                )],
            )
            .await
            .expect("Could not insert mdoc credential");

        let fetched = storage
            .fetch_unique_attestations_by_credential_kinds(HashSet::from([CredentialKind::new(
                Format::SdJwt,
                attestation_type.clone(),
            )]))
            .await
            .expect("Could not fetch unique attestations by types and formats");

        assert!(
            fetched.is_empty(),
            "querying an mdoc attestation type as SD-JWT must not return the mdoc copy"
        );
    }

    /// Returns the mdoc doctype and the SD-JWT `vct` of the inserted PIDs.
    async fn insert_pid_in_both_formats(storage: &mut MockHardwareDatabaseStorage) -> (String, String) {
        let mdoc = Mdoc::new_mock().await;

        let holder_key = SigningKey::generate();
        let sd_jwt = DecodedSdJwt::try_from(
            SignedSdJwt::pid_example(&ISSUER_KEY, &PublicKeyRef::from(holder_key.verifying_key())).into_verified(),
        )
        .unwrap();

        let mdoc_doc_type = mdoc.doc_type().to_string();
        let sd_jwt_vct = sd_jwt.sd_jwt().claims().vct.clone();

        let mdoc_contents = CredentialContents {
            expires: None,
            not_before: None,
            ..CredentialContents::from_mdoc(mdoc.clone()).unwrap()
        };
        let sd_jwt_contents = CredentialContents {
            expires: None,
            not_before: None,
            ..CredentialContents::from_sd_jwt(sd_jwt.clone()).unwrap()
        };

        let normalized_metadata = NormalizedTypeMetadata::nl_pid_example();

        storage
            .insert_credentials(
                Utc::now(),
                vec![
                    (
                        CredentialWithMetadata::new(
                            IssuedCredentialCopies::Mdoc(vec_nonempty![MdocCopy {
                                key_identifier: "mdoc_key_id".to_string(),
                                mdoc
                            }]),
                            mdoc_contents,
                            Vec::<String>::new(),
                            IssuedCredentialMetadata::CredentialMetadata(FormatCredentialMetadata::MsoMdoc(
                                nl_pid_mdoc_credential_metadata_example(),
                            )),
                            IssuerRegistration::new_mock(),
                        ),
                        AttestationPresentation::new_mock(),
                    ),
                    (
                        CredentialWithMetadata::new(
                            IssuedCredentialCopies::SdJwt(vec_nonempty![SdJwtCopy {
                                key_identifier: "sd_jwt_key_id".to_string(),
                                sd_jwt,
                            }]),
                            sd_jwt_contents,
                            normalized_metadata.extended_vcts(),
                            IssuedCredentialMetadata::nl_pid_example(),
                            IssuerRegistration::new_mock(),
                        ),
                        AttestationPresentation::new_mock(),
                    ),
                ],
            )
            .await
            .expect("Could not insert credentials");

        (mdoc_doc_type, sd_jwt_vct)
    }

    #[rstest]
    #[case::unchecked(None, true)]
    #[case::valid(Some(RevocationStatus::Valid), true)]
    #[case::undetermined(Some(RevocationStatus::Undetermined), true)]
    #[case::revoked(Some(RevocationStatus::Revoked), true)]
    #[case::corrupted(Some(RevocationStatus::Corrupted), false)]
    #[tokio::test]
    async fn test_fetch_valid_unique_attestations_revocation_status(
        #[case] status: Option<RevocationStatus>,
        #[case] should_be_returned: bool,
    ) {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;
        let (mdoc_doc_type, sd_jwt_vct) = insert_pid_in_both_formats(&mut storage).await;

        if let Some(status) = status {
            let updates = storage
                .fetch_unique_attestations()
                .await
                .unwrap()
                .into_iter()
                .map(|copy| (copy.attestation_copy_id(), status))
                .collect();
            storage.update_revocation_statuses(updates).await.unwrap();
        }

        let fetched = storage
            .fetch_valid_unique_attestations_by_credential_kinds(
                HashSet::from([
                    CredentialKind::new(Format::MsoMdoc, mdoc_doc_type.clone()),
                    CredentialKind::new(Format::SdJwt, sd_jwt_vct.clone()),
                ]),
                MockTimeGenerator::default(),
            )
            .await
            .unwrap();

        assert_eq!(fetched.len(), if should_be_returned { 2 } else { 0 });
        // Check that fetching the attestation did not change the revocation status.
        assert!(fetched.iter().all(|copy| copy.revocation_status == status));
    }

    #[tokio::test]
    async fn test_query_by_empty_set_of_credential_kinds_matches_nothing() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        insert_pid_in_both_formats(&mut storage).await;

        // Guard the test itself: the database should not be empty.
        assert!(storage.has_any_attestations().await.unwrap());

        let fetched = storage
            .fetch_unique_attestations_by_credential_kinds(HashSet::new())
            .await
            .expect("Could not fetch unique attestations by credential kinds");

        assert!(fetched.is_empty());

        let fetched = storage
            .fetch_unique_attestations_by_credential_kinds(HashSet::new())
            .await
            .expect("Could not fetch unique attestations by types and single format");

        assert!(fetched.is_empty());

        let fetched = storage
            .fetch_valid_unique_attestations_by_credential_kinds(HashSet::new(), MockTimeGenerator::default())
            .await
            .expect("Could not fetch valid unique attestations by types and format");

        assert!(fetched.is_empty());

        let has_any = storage
            .has_any_attestations_with_credential_kinds(HashSet::new())
            .await
            .expect("Could not determine if any attestations with credential kinds exist");

        assert!(!has_any);
    }

    #[tokio::test]
    async fn test_query_by_multiple_credential_kinds() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        let (mdoc_doc_type, sd_jwt_vct) = insert_pid_in_both_formats(&mut storage).await;

        let mdoc_kind = CredentialKind::new(Format::MsoMdoc, mdoc_doc_type);
        let sd_jwt_kind = CredentialKind::new(Format::SdJwt, sd_jwt_vct);
        let unknown_mdoc_kind = CredentialKind::new(Format::MsoMdoc, "urn:example:unknown:1".to_string());

        // Requesting both kinds should return both attestations, one for each format.
        let fetched = storage
            .fetch_unique_attestations_by_credential_kinds(HashSet::from([mdoc_kind.clone(), sd_jwt_kind.clone()]))
            .await
            .expect("Could not fetch unique attestations by credential kinds");

        assert_eq!(fetched.len(), 2);
        assert_eq!(
            fetched
                .iter()
                .map(|copy| match copy.attestation.data {
                    StoredAttestation::MsoMdoc(..) => Format::MsoMdoc,
                    StoredAttestation::SdJwt(..) => Format::SdJwt,
                })
                .collect::<HashSet<_>>(),
            HashSet::from([Format::MsoMdoc, Format::SdJwt])
        );

        // Requesting a single kind should only return the attestation stored in that format.
        let fetched = storage
            .fetch_unique_attestations_by_credential_kinds(HashSet::from([sd_jwt_kind.clone()]))
            .await
            .expect("Could not fetch unique attestations by credential kinds");

        assert_eq!(fetched.len(), 1);
        assert_matches!(fetched.first().unwrap().attestation.data, StoredAttestation::SdJwt(..));

        // A kind that does not match should not widen the result.
        let fetched = storage
            .fetch_unique_attestations_by_credential_kinds(HashSet::from([
                mdoc_kind.clone(),
                unknown_mdoc_kind.clone(),
            ]))
            .await
            .expect("Could not fetch unique attestations by credential kinds");

        assert_eq!(fetched.len(), 1);
        assert_matches!(
            fetched.first().unwrap().attestation.data,
            StoredAttestation::MsoMdoc(..)
        );

        // The same holds for the existence check, which should only be true if at least one of the kinds matches.
        let has_any = storage
            .has_any_attestations_with_credential_kinds(HashSet::from([unknown_mdoc_kind.clone(), sd_jwt_kind.clone()]))
            .await
            .expect("Could not determine if any attestations with credential kinds exist");

        assert!(has_any);

        let has_any = storage
            .has_any_attestations_with_credential_kinds(HashSet::from([unknown_mdoc_kind.clone()]))
            .await
            .expect("Could not determine if any attestations with credential kinds exist");

        assert!(!has_any);
    }

    /// Inserts an SD-JWT attestation of the provided attestation type, which extends the provided attestation types and
    /// of which the single copy is identified by the provided key identifier. Note that the attestation type and the
    /// extended attestation types are stored as provided and do not have to match the contents of the SD-JWT or its
    /// type metadata, which allows for attestations that extend more than one attestation type.
    async fn insert_sd_jwt_extending_types(
        storage: &mut MockHardwareDatabaseStorage,
        attestation_type: &str,
        key_identifier: &str,
        extended_attestation_types: &[&str],
    ) {
        let holder_key = SigningKey::generate();
        let sd_jwt = DecodedSdJwt::try_from(
            SignedSdJwt::pid_example(&ISSUER_KEY, &PublicKeyRef::from(holder_key.verifying_key())).into_verified(),
        )
        .unwrap();
        let contents = CredentialContents {
            attestation_type: attestation_type.to_string(),
            expires: None,
            not_before: None,
            ..CredentialContents::from_sd_jwt(sd_jwt.clone()).unwrap()
        };

        storage
            .insert_credentials(
                Utc::now(),
                vec![(
                    CredentialWithMetadata::new(
                        IssuedCredentialCopies::SdJwt(vec_nonempty![SdJwtCopy {
                            key_identifier: key_identifier.to_string(),
                            sd_jwt,
                        }]),
                        contents,
                        extended_attestation_types.iter().copied(),
                        IssuedCredentialMetadata::nl_pid_example(),
                        IssuerRegistration::new_mock(),
                    ),
                    AttestationPresentation::new_mock(),
                )],
            )
            .await
            .expect("Could not insert SD-JWT credential");
    }

    #[tokio::test]
    async fn test_fetch_valid_unique_attestations_matches_multiple_extended_types() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        insert_sd_jwt_extending_types(
            &mut storage,
            "urn:example:child:1",
            "child",
            &["urn:example:parent_a:1", "urn:example:parent_b:1"],
        )
        .await;
        insert_sd_jwt_extending_types(
            &mut storage,
            "urn:example:other_child:1",
            "other_child",
            &["urn:example:parent_c:1"],
        )
        .await;

        async fn fetch_key_identifiers(
            storage: &MockHardwareDatabaseStorage,
            attestation_types: &[&str],
            format: Format,
        ) -> Vec<String> {
            storage
                .fetch_valid_unique_attestations_by_credential_kinds(
                    credential_kinds(&attestation_types.iter().map(ToString::to_string).collect(), format),
                    MockTimeGenerator::default(),
                )
                .await
                .expect("Could not fetch valid unique attestations by types and format")
                .iter()
                .map(|copy| match &copy.attestation.data {
                    StoredAttestation::SdJwt(..) => copy.attestation.key_identifier.clone(),
                    StoredAttestation::MsoMdoc(..) => panic!("should not match an mdoc attestation"),
                })
                .sorted()
                .collect()
        }

        // Requesting either of the extended attestation types should match the attestation that extends it.
        assert_eq!(
            fetch_key_identifiers(&storage, &["urn:example:parent_a:1"], Format::SdJwt).await,
            vec!["child"]
        );
        assert_eq!(
            fetch_key_identifiers(&storage, &["urn:example:parent_b:1"], Format::SdJwt).await,
            vec!["child"]
        );

        // Requesting both extended attestation types of the same attestation should still match it only once.
        assert_eq!(
            fetch_key_identifiers(
                &storage,
                &["urn:example:parent_a:1", "urn:example:parent_b:1"],
                Format::SdJwt
            )
            .await,
            vec!["child"]
        );

        // A requested attestation type that matches nothing should not suppress one that does.
        assert_eq!(
            fetch_key_identifiers(
                &storage,
                &["urn:example:parent_a:1", "urn:example:unknown:1"],
                Format::SdJwt
            )
            .await,
            vec!["child"]
        );

        // Extended attestation types of different attestations should match each of those attestations.
        assert_eq!(
            fetch_key_identifiers(
                &storage,
                &["urn:example:parent_a:1", "urn:example:parent_c:1"],
                Format::SdJwt
            )
            .await,
            vec!["child", "other_child"]
        );

        // Requesting an attestation type directly should match it, in combination with an extended type of the other.
        assert_eq!(
            fetch_key_identifiers(
                &storage,
                &["urn:example:child:1", "urn:example:parent_c:1"],
                Format::SdJwt
            )
            .await,
            vec!["child", "other_child"]
        );

        // Requesting only attestation types that match nothing should return nothing.
        assert!(
            fetch_key_identifiers(
                &storage,
                &["urn:example:unknown_a:1", "urn:example:unknown_b:1"],
                Format::SdJwt
            )
            .await
            .is_empty()
        );

        // The attestations are stored in the SD-JWT format, so requesting their extended attestation types as mdoc
        // should not match them.
        assert!(
            fetch_key_identifiers(
                &storage,
                &["urn:example:parent_a:1", "urn:example:parent_c:1"],
                Format::MsoMdoc
            )
            .await
            .is_empty()
        );

        // Matching the attestation type exactly should never take the extended attestation types into account.
        let fetched = storage
            .fetch_unique_attestations_by_credential_kinds(HashSet::from([
                CredentialKind::new(Format::SdJwt, "urn:example:parent_a:1".to_string()),
                CredentialKind::new(Format::SdJwt, "urn:example:parent_c:1".to_string()),
            ]))
            .await
            .expect("Could not fetch unique attestations by credential kinds");

        assert!(fetched.is_empty());
    }

    #[tokio::test]
    async fn test_sd_jwt_storage() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        let state = storage.state().await.unwrap();
        assert!(matches!(state, StorageState::Opened));

        let holder_key = SigningKey::generate();
        let sd_jwt = DecodedSdJwt::try_from(
            SignedSdJwt::pid_example(&ISSUER_KEY, &PublicKeyRef::from(holder_key.verifying_key())).into_verified(),
        )
        .unwrap();

        let issued_copies = IssuedCredentialCopies::SdJwt(vec_nonempty![
            SdJwtCopy {
                key_identifier: "sd_jwt_key_id".to_string(),
                sd_jwt: sd_jwt.clone()
            },
            SdJwtCopy {
                key_identifier: "sd_jwt_key_id".to_string(),
                sd_jwt: sd_jwt.clone()
            },
            SdJwtCopy {
                key_identifier: "sd_jwt_key_id".to_string(),
                sd_jwt: sd_jwt.clone()
            },
        ]);

        let attestation_type = sd_jwt.sd_jwt().claims().vct.clone();
        let normalized_metadata = NormalizedTypeMetadata::nl_pid_example();

        let attestations = storage
            .fetch_unique_attestations()
            .await
            .expect("Could not fetch unique attestations");

        assert!(attestations.is_empty());

        assert!(!has_any_pid_attestations(&storage, Format::SdJwt).await);
        assert!(!storage.has_any_attestations().await.unwrap());

        // Insert sd_jwts
        storage
            .insert_credentials(
                Utc::now(),
                vec![(
                    CredentialWithMetadata::new(
                        issued_copies,
                        CredentialContents::from_sd_jwt(sd_jwt.clone()).unwrap(),
                        normalized_metadata.extended_vcts(),
                        IssuedCredentialMetadata::nl_pid_example(),
                        IssuerRegistration::new_mock(),
                    ),
                    AttestationPresentation::new_mock(),
                )],
            )
            .await
            .expect("Could not insert SD-JWT");

        assert!(has_any_pid_attestations(&storage, Format::SdJwt).await);
        // The PID is stored in the SD-JWT format, so it should not be found when the mdoc format is requested.
        assert!(!has_any_pid_attestations(&storage, Format::MsoMdoc).await);
        assert!(storage.has_any_attestations().await.unwrap());

        let fetched_unique = storage
            .fetch_unique_attestations()
            .await
            .expect("Could not fetch unique attestations");

        // Only one unique `AttestationCopy` should be returned and it should match all copies.
        assert_eq!(fetched_unique.len(), 1);
        let attestation_copy1 = fetched_unique.first().unwrap();

        assert_matches!(
            &attestation_copy1.attestation,
            WithKeyIdentifier {
                key_identifier,
                data: StoredAttestation::SdJwt(stored)
            } if key_identifier == "sd_jwt_key_id" && *stored == sd_jwt
        );
        assert_eq!(
            attestation_copy1.metadata,
            StoredAttestationMetadata::TypeMetadata(normalized_metadata.clone())
        );

        // Only one unique `AttestationCopy` should be returned when querying
        // the attestation type, but not when the queried format is mdoc.
        let attestation_types = HashSet::from([attestation_type.clone()]);
        let attestation_types_and_formats =
            HashSet::from([CredentialKind::new(Format::SdJwt, attestation_type.clone())]);
        let fetched_unique_any = storage
            .fetch_unique_attestations_by_credential_kinds(attestation_types_and_formats)
            .await
            .expect("Could not fetch unique attestations by types and formats");

        let fetched_unique_mdoc = storage
            .fetch_valid_unique_attestations_by_credential_kinds(
                credential_kinds(&attestation_types, Format::MsoMdoc),
                MockTimeGenerator::default(),
            )
            .await
            .expect("Could not fetch unique attestations by types and format");

        let fetched_unique_sd_jwt = storage
            .fetch_valid_unique_attestations_by_credential_kinds(
                credential_kinds(&attestation_types, Format::SdJwt),
                MockTimeGenerator::default(),
            )
            .await
            .expect("Could not fetch unique attestations by types and format");

        let fetched_unique_other = storage
            .fetch_valid_unique_attestations_by_credential_kinds(
                credential_kinds(&HashSet::from(["other".to_owned()]), Format::SdJwt),
                MockTimeGenerator::default(),
            )
            .await
            .expect("Could not fetch unique attestations by types and format");

        assert_eq!(fetched_unique_any.len(), 1);
        assert_matches!(
            &fetched_unique_any.first().unwrap().attestation,
            WithKeyIdentifier {
                key_identifier,
                data: StoredAttestation::SdJwt(stored)
            } if key_identifier == "sd_jwt_key_id" && *stored == sd_jwt
        );
        assert!(fetched_unique_mdoc.is_empty());
        assert_eq!(fetched_unique_sd_jwt.len(), 1);
        assert_matches!(
            &fetched_unique_sd_jwt.first().unwrap().attestation,
            WithKeyIdentifier {
                key_identifier,
                data: StoredAttestation::SdJwt(stored)
            } if key_identifier == "sd_jwt_key_id" && *stored == sd_jwt
        );
        assert!(fetched_unique_other.is_empty());

        // Test that fetching extended VCTs also works.
        let extended_vcts = normalized_metadata
            .extended_vcts()
            .map(ToOwned::to_owned)
            .collect::<HashSet<_>>();

        assert!(!extended_vcts.is_empty());

        let fetched_unique = storage
            .fetch_valid_unique_attestations_by_credential_kinds(
                credential_kinds(&extended_vcts, Format::SdJwt),
                MockTimeGenerator::default(),
            )
            .await
            .expect("Could not fetch unique attestations by types and format");

        assert_eq!(fetched_unique.len(), 1);
        assert_matches!(
            &fetched_unique.first().unwrap().attestation,
            WithKeyIdentifier {
                key_identifier,
                data: StoredAttestation::SdJwt(stored)
            } if key_identifier == "sd_jwt_key_id" && *stored == sd_jwt
        );

        // The queries that match the attestation type exactly should not return anything for the extended VCTs, even
        // though the attestation is stored in the SD-JWT format.
        let fetched_unique = storage
            .fetch_unique_attestations_by_credential_kinds(credential_kinds(&extended_vcts, Format::SdJwt))
            .await
            .expect("Could not fetch unique attestations by types and single format");

        assert!(fetched_unique.is_empty());

        let fetched_unique = storage
            .fetch_unique_attestations_by_credential_kinds(credential_kinds(&extended_vcts, Format::SdJwt))
            .await
            .expect("Could not fetch unique attestations by types and formats");

        assert!(fetched_unique.is_empty());

        // Should not return not yet valid attestations.
        let fetched = storage
            .fetch_valid_unique_attestations_by_credential_kinds(
                credential_kinds(&attestation_types, Format::SdJwt),
                MockTimeGenerator::new(Utc.timestamp_nanos(0)),
            )
            .await
            .expect("Could not fetch unique attestations by types and format");
        assert!(fetched.is_empty());

        // Should not return expired attestations.
        let fetched = storage
            .fetch_valid_unique_attestations_by_credential_kinds(
                credential_kinds(&attestation_types, Format::SdJwt),
                MockTimeGenerator::new(Utc::now() + Days::new(366)),
            )
            .await
            .expect("Could not fetch unique attestations by types and format");
        assert!(fetched.is_empty());
    }

    #[rstest]
    #[case::renew_with_type_metadata(true)]
    #[case::clear_optional_fields_with_fallback_metadata(false)]
    #[tokio::test]
    async fn test_insert_and_update_attestations(#[case] with_optional_fields: bool) {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        let state = storage.state().await.unwrap();
        assert!(matches!(state, StorageState::Opened));

        // Create issued_copies that will be inserted into the database
        let holder_key = SigningKey::generate();
        let sd_jwt = DecodedSdJwt::try_from(
            SignedSdJwt::pid_example(&ISSUER_KEY, &PublicKeyRef::from(holder_key.verifying_key())).into_verified(),
        )
        .unwrap();

        let issued_copies = IssuedCredentialCopies::SdJwt(vec_nonempty![
            SdJwtCopy {
                key_identifier: "sd_jwt_key_id".to_string(),
                sd_jwt: sd_jwt.clone()
            },
            SdJwtCopy {
                key_identifier: "sd_jwt_key_id".to_string(),
                sd_jwt: sd_jwt.clone()
            },
            SdJwtCopy {
                key_identifier: "sd_jwt_key_id".to_string(),
                sd_jwt: sd_jwt.clone()
            },
        ]);

        let attestation_type = sd_jwt.sd_jwt().claims().vct.clone();
        let initial_expiration: DateTime<Utc> = sd_jwt.sd_jwt().claims().exp.unwrap().into();
        let initial_metadata = NormalizedTypeMetadata::nl_pid_example();
        let initial_extended_types = initial_metadata.extended_vcts().map(str::to_string).collect();

        let attestations = storage
            .fetch_unique_attestations()
            .await
            .expect("Could not fetch unique attestations");

        assert!(attestations.is_empty());

        let mut attestation_presentation = AttestationPresentation::new_mock();

        let initial_issuer_registration = IssuerRegistration::new_mock();

        // Insert sd_jwt
        storage
            .insert_credentials(
                Utc::now(),
                vec![(
                    CredentialWithMetadata::new(
                        issued_copies.clone(),
                        CredentialContents::from_sd_jwt(sd_jwt.clone()).unwrap(),
                        initial_metadata.extended_vcts(),
                        IssuedCredentialMetadata::nl_pid_example(),
                        initial_issuer_registration.clone(),
                    ),
                    attestation_presentation.clone(),
                )],
            )
            .await
            .expect("Could not insert mdocs");

        let attestations = storage
            .fetch_unique_attestations()
            .await
            .expect("Could not fetch unique attestations");

        // One matching attestation should be returned
        assert_eq!(attestations.len(), 1);

        let inserted_attestation_copy = attestations.first().unwrap();
        assert_eq!(
            serde_json::to_value(&inserted_attestation_copy.issuer_registration).unwrap(),
            serde_json::to_value(&initial_issuer_registration).unwrap(),
        );
        let StoredAttestation::SdJwt(inserted_attestation) = &inserted_attestation_copy.attestation.data else {
            panic!("Attestation is not an SD-JWT")
        };

        // After insertion, there should be one issuance event
        let fetched_events = storage.fetch_wallet_events().await.unwrap();
        assert_eq!(fetched_events.len(), 1);

        let renewed_parent_type = "urn:example:renewed:parent:1";
        let renewed_attestation_type = "urn:example:pid:nl:2";
        let (renewed_metadata, expected_metadata, renewed_extended_types) = if with_optional_fields {
            let (vct, integrity, documents) = TypeMetadataDocuments::new_metadata_chain(vec_nonempty![
                TypeMetadata::example_with_claim_name(renewed_attestation_type, "family_name"),
                TypeMetadata::empty_example_with_attestation_type(renewed_parent_type),
            ])
            .unwrap();
            let (normalized, documents) = documents.into_normalized(&vct).unwrap();
            let extended_types = normalized.extended_vcts().map(str::to_string).collect::<Vec<_>>();
            let expected_metadata = StoredAttestationMetadata::TypeMetadata(normalized.clone());
            (
                IssuedCredentialMetadata::TypeMetadata {
                    normalized,
                    verified: documents.into_verified(integrity).unwrap(),
                },
                expected_metadata,
                extended_types,
            )
        } else {
            let metadata = CredentialMetadata::from(&initial_metadata);
            (
                IssuedCredentialMetadata::CredentialMetadata(FormatCredentialMetadata::SdJwt(metadata.clone())),
                StoredAttestationMetadata::CredentialMetadata(FormatCredentialMetadata::SdJwt(metadata)),
                Vec::new(),
            )
        };

        // Renew just before the original expiry, with another attestation type and a later expiry or no validity
        // bounds.
        let renewal_time = initial_expiration - Days::new(1);
        let (mut payload, _) = CredentialPayload::nl_pid_example(&MockTimeGenerator::new(renewal_time));
        payload.contents.attestation_type = renewed_attestation_type.to_string();
        payload.contents.not_before = with_optional_fields.then_some(renewal_time.into());
        payload.contents.expires = with_optional_fields.then_some((initial_expiration + Days::new(365)).into());
        let sd_jwt = decoded_sd_jwt_from_credential_payload(
            payload,
            match &renewed_metadata {
                IssuedCredentialMetadata::TypeMetadata { normalized, .. } => Some(normalized),
                IssuedCredentialMetadata::CredentialMetadata(_) => None,
            },
            &ISSUER_KEY,
        );
        let expected_validity = ValidityWindow {
            valid_from: sd_jwt.sd_jwt().claims().nbf.map(Into::into),
            valid_until: sd_jwt.sd_jwt().claims().exp.map(Into::into),
        };

        let issued_copies = IssuedCredentialCopies::SdJwt(vec_nonempty![
            SdJwtCopy {
                key_identifier: "sd_jwt_key_id".to_string(),
                sd_jwt: sd_jwt.clone()
            },
            SdJwtCopy {
                key_identifier: "sd_jwt_key_id".to_string(),
                sd_jwt: sd_jwt.clone()
            },
            SdJwtCopy {
                key_identifier: "sd_jwt_key_id".to_string(),
                sd_jwt: sd_jwt.clone()
            },
        ]);

        attestation_presentation.identity = AttestationIdentity::Fixed {
            id: attestations[0].attestation_id,
        };

        let renewed_issuer_registration = IssuerRegistration::new_mock();

        // Update sd_jwt
        storage
            .update_credentials(
                renewal_time,
                vec![(
                    CredentialWithMetadata::new(
                        issued_copies,
                        CredentialContents::from_sd_jwt(sd_jwt).unwrap(),
                        renewed_extended_types,
                        renewed_metadata,
                        renewed_issuer_registration.clone(),
                    ),
                    attestation_presentation,
                )],
            )
            .await
            .expect("Could not update sd-jwts");

        let attestations = storage
            .fetch_unique_attestations()
            .await
            .expect("Could not fetch unique attestations");

        // After updating, there should still be one attestation
        assert_eq!(attestations.len(), 1);

        let updated_attestation_copy = attestations.first().unwrap();
        assert_eq!(updated_attestation_copy.validity_window, expected_validity);
        assert_eq!(updated_attestation_copy.metadata, expected_metadata);
        assert_eq!(
            serde_json::to_value(&updated_attestation_copy.issuer_registration).unwrap(),
            serde_json::to_value(&renewed_issuer_registration).unwrap(),
        );
        assert_ne!(
            initial_issuer_registration.access_certificate(),
            renewed_issuer_registration.access_certificate(),
        );
        let StoredAttestation::SdJwt(updated_attestation) = &updated_attestation_copy.attestation.data else {
            panic!("Attestation is not an SD-JWT")
        };

        assert_eq!(
            inserted_attestation_copy.attestation_id,
            updated_attestation_copy.attestation_id
        );
        assert_ne!(
            inserted_attestation_copy.attestation_copy_id,
            updated_attestation_copy.attestation_copy_id
        );
        assert_ne!(inserted_attestation, updated_attestation);

        // The renewed card must still be available for disclosure after its original expiry, by its renewed
        // attestation type only.
        let after_original_expiry = MockTimeGenerator::new(initial_expiration + Days::new(1));
        for (attestation_type, expected_count) in [(attestation_type, 0), (renewed_attestation_type.to_string(), 1)] {
            let fetched = storage
                .fetch_valid_unique_attestations_by_credential_kinds(
                    credential_kinds(&HashSet::from([attestation_type]), Format::SdJwt),
                    after_original_expiry.clone(),
                )
                .await
                .unwrap();
            assert_eq!(fetched.len(), expected_count);
        }

        // Matching uses the renewed extended types, including clearing them for fallback metadata.
        for (extended_types, expected_count) in [
            (initial_extended_types, 0),
            (
                HashSet::from([renewed_parent_type.to_string()]),
                usize::from(with_optional_fields),
            ),
        ] {
            let fetched = storage
                .fetch_valid_unique_attestations_by_credential_kinds(
                    credential_kinds(&extended_types, Format::SdJwt),
                    after_original_expiry.clone(),
                )
                .await
                .unwrap();
            assert_eq!(fetched.len(), expected_count);
        }

        // Incrementing the usage_count of the attestation ensures a new copy is returned next time unique attestations
        // are queried
        storage
            .increment_attestation_copies_usage_count(vec![updated_attestation_copy.attestation_copy_id])
            .await
            .expect("Could not increment usage count for attestation copy");

        let attestations = storage
            .fetch_unique_attestations()
            .await
            .expect("Could not fetch unique attestations");

        let next_updated_attestation_copy = attestations.first().unwrap();
        let StoredAttestation::SdJwt(next_updated_attestation) = &next_updated_attestation_copy.attestation.data else {
            panic!("Attestation is not an SD-JWT")
        };

        assert_eq!(
            updated_attestation_copy.attestation_id,
            next_updated_attestation_copy.attestation_id,
        );
        assert_ne!(
            updated_attestation_copy.attestation_copy_id,
            next_updated_attestation_copy.attestation_copy_id,
        );
        assert_eq!(updated_attestation, next_updated_attestation);

        // And there should be two events, of which the most recent one should be a renew event
        let fetched_events = storage.fetch_wallet_events().await.unwrap();
        assert_eq!(fetched_events.len(), 2);
        assert_matches!(fetched_events[0], WalletEvent::Issuance { renewed, .. } if renewed);
    }

    #[tokio::test]
    async fn test_storing_disclosure_cancel_event() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        // State should be Opened.
        let state = storage.state().await.unwrap();
        assert!(matches!(state, StorageState::Opened));

        let timestamp = Utc.with_ymd_and_hms(2023, 11, 29, 10, 50, 45).unwrap();
        let organization = Organization::new_mock();

        // No data shared with RP
        assert!(!storage.did_share_data_with_relying_party(&organization).await.unwrap());

        // Log cancel event
        storage
            .log_disclosure_event(
                timestamp,
                vec![],
                &organization,
                DisclosureStatus::Cancelled,
                DisclosureType::Regular,
            )
            .await
            .unwrap();

        let fetched_events = storage.fetch_wallet_events().await.unwrap();

        // Cancel event should exist
        assert_eq!(fetched_events.len(), 1);
        assert_eq!(fetched_events.first().unwrap().timestamp(), &timestamp);
        assert_matches!(
            &fetched_events[0],
            WalletEvent::Disclosure { organization: stored_organization, .. }
                if stored_organization.as_ref() == &organization
        );

        // Still no data shared with RP
        assert!(!storage.did_share_data_with_relying_party(&organization).await.unwrap());
    }

    #[tokio::test]
    async fn test_storing_disclosure_error_event_without_data() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        // State should be Opened.
        let state = storage.state().await.unwrap();
        assert!(matches!(state, StorageState::Opened));

        let timestamp = Utc.with_ymd_and_hms(2023, 11, 29, 10, 50, 45).unwrap();
        let organization = Organization::new_mock();

        // No data shared with RP
        assert!(!storage.did_share_data_with_relying_party(&organization).await.unwrap());

        // Log error event
        storage
            .log_disclosure_event(
                timestamp,
                vec![],
                &organization,
                DisclosureStatus::Error,
                DisclosureType::Regular,
            )
            .await
            .unwrap();

        let fetched_events = storage.fetch_wallet_events().await.unwrap();

        // Error event should exist
        assert_eq!(fetched_events.len(), 1);
        assert_eq!(fetched_events.first().unwrap().timestamp(), &timestamp);

        // Still no data shared with RP
        assert!(!storage.did_share_data_with_relying_party(&organization).await.unwrap());
    }

    #[tokio::test]
    async fn test_storing_disclosure_error_event_with_data() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        // State should be Opened.
        let state = storage.state().await.unwrap();
        assert!(matches!(state, StorageState::Opened));

        let issuance_timestamp = Utc::now();
        let disclosure_timestamp = Utc::now() + Duration::days(1);
        let earlier_disclosure_timestamp = Utc::now() - Duration::days(32);
        let organization = Organization::new_mock();

        // No data shared with RP
        assert!(!storage.did_share_data_with_relying_party(&organization).await.unwrap());

        let (attestation_id, sd_jwt) =
            insert_sd_jwt_credential(&mut storage, "sd_jwt_key_id", issuance_timestamp, 1).await;

        let normalized_metadata = VerifiedTypeMetadataDocuments::nl_pid_example().to_normalized().unwrap();

        let attestation = AttestationPresentation::create_from_sd_jwt_claims(
            AttestationIdentity::Fixed { id: attestation_id },
            normalized_metadata.vct().to_string(),
            normalized_metadata,
            organization.clone().into(),
            AttestationValidity {
                revocation_status: None,
                validity_window: ValidityWindow::new_valid_mock(),
            },
            sd_jwt.decoded_claims().clone(),
            &EmptyPresentationConfig,
        )
        .unwrap();

        storage
            .log_disclosure_event(
                disclosure_timestamp,
                vec![attestation.clone(), attestation.clone()],
                &organization,
                DisclosureStatus::Error,
                DisclosureType::Regular,
            )
            .await
            .unwrap();
        storage
            .log_disclosure_event(
                earlier_disclosure_timestamp,
                vec![attestation.clone(), attestation],
                &organization,
                DisclosureStatus::Error,
                DisclosureType::Regular,
            )
            .await
            .unwrap();

        let fetched_events = storage.fetch_wallet_events().await.unwrap();

        // Error event should exist
        assert_eq!(fetched_events.len(), 3);
        assert_eq!(fetched_events[0].timestamp(), &disclosure_timestamp);
        assert_matches!(&fetched_events[0], WalletEvent::Disclosure { attestations, .. } if attestations.len() == 2);
        assert_eq!(fetched_events[1].timestamp(), &issuance_timestamp);
        assert_eq!(fetched_events[2].timestamp(), &earlier_disclosure_timestamp);
        assert_matches!(&fetched_events[2], WalletEvent::Disclosure { attestations, .. } if attestations.len() == 2);

        // Still no data has been shared with RP, because we only consider Successful events
        assert!(!storage.did_share_data_with_relying_party(&organization).await.unwrap());

        let events_by_attestation_id = storage
            .fetch_wallet_events_by_attestation_id(attestation_id)
            .await
            .unwrap();
        assert_eq!(events_by_attestation_id.len(), 3);

        // Recent events should not include the disclosure event with the 'earlier_disclosure_timestamp'
        let events = storage.fetch_recent_wallet_events().await.unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(fetched_events[0].timestamp(), &disclosure_timestamp);
        assert_eq!(fetched_events[1].timestamp(), &issuance_timestamp);
    }

    #[tokio::test]
    async fn test_event_log_storage_ordering() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        // State should be Opened.
        let state = storage.state().await.unwrap();
        assert!(matches!(state, StorageState::Opened));
        test_history_ordering(&mut storage).await;
    }

    pub(crate) async fn test_history_ordering(storage: &mut impl Storage) {
        let timestamp1 = Utc.with_ymd_and_hms(2023, 11, 29, 10, 50, 45).unwrap();
        let timestamp2 = Utc.with_ymd_and_hms(2023, 11, 25, 12, 00, 00).unwrap();
        let timestamp3 = Utc.with_ymd_and_hms(2023, 11, 21, 13, 37, 00).unwrap();
        let timestamp4 = Utc.with_ymd_and_hms(2023, 11, 11, 11, 11, 00).unwrap();
        let organization = Organization::new_mock();

        let holder_key = SigningKey::generate();
        let sd_jwt = DecodedSdJwt::try_from(
            SignedSdJwt::pid_example(&ISSUER_KEY, &PublicKeyRef::from(holder_key.verifying_key())).into_verified(),
        )
        .unwrap();

        let issued_copies = IssuedCredentialCopies::SdJwt(vec_nonempty![SdJwtCopy {
            key_identifier: "sd_jwt_key_id".to_string(),
            sd_jwt: sd_jwt.clone()
        }]);

        let contents = CredentialContents::from_sd_jwt(sd_jwt).unwrap();

        // Insert sd_jwts
        let normalized_metadata = NormalizedTypeMetadata::nl_pid_example();
        let metadata = IssuedCredentialMetadata::nl_pid_example();

        storage
            .insert_credentials(
                timestamp1,
                vec![
                    (
                        CredentialWithMetadata::new(
                            issued_copies.clone(),
                            contents.clone(),
                            normalized_metadata.extended_vcts(),
                            metadata.clone(),
                            IssuerRegistration::new_mock(),
                        ),
                        AttestationPresentation::new_mock(),
                    ),
                    (
                        CredentialWithMetadata::new(
                            issued_copies,
                            contents,
                            normalized_metadata.extended_vcts(),
                            metadata,
                            IssuerRegistration::new_mock(),
                        ),
                        AttestationPresentation::new_mock(),
                    ),
                ],
            )
            .await
            .expect("Could not insert mdocs");

        let attestations = storage
            .fetch_unique_attestations()
            .await
            .expect("Could not fetch unique attestations")
            .into_iter()
            .map(|attestation| {
                let StoredAttestationCopy {
                    attestation:
                        WithKeyIdentifier {
                            data: StoredAttestation::SdJwt(sd_jwt),
                            ..
                        },
                    attestation_id,
                    ..
                } = attestation
                else {
                    panic!("should fetch SD-JWT");
                };

                let normalized_metadata = VerifiedTypeMetadataDocuments::nl_pid_example().to_normalized().unwrap();

                let payload = CredentialPayload::from_sd_jwt(sd_jwt).unwrap();
                AttestationPresentation::create_from_attributes(
                    AttestationIdentity::Fixed { id: attestation_id },
                    Format::SdJwt,
                    normalized_metadata.vct().to_string(),
                    normalized_metadata,
                    organization.clone().into(),
                    AttestationValidity {
                        revocation_status: None,
                        validity_window: ValidityWindow::new_valid_mock(),
                    },
                    &payload.contents.attributes,
                    &EmptyPresentationConfig,
                )
                .unwrap()
            })
            .collect_vec();

        // No data shared with RP
        assert!(!storage.did_share_data_with_relying_party(&organization).await.unwrap());

        let AttestationIdentity::Fixed { id: attestation1_id } = attestations[0].identity else {
            panic!("expected fixed identity");
        };
        let attestation1 = attestations[0].clone();
        let attestation2 = attestations[1].clone();

        storage
            .log_disclosure_event(
                timestamp4,
                vec![attestation1],
                &organization,
                DisclosureStatus::Success,
                DisclosureType::Regular,
            )
            .await
            .unwrap();

        storage
            .log_disclosure_event(
                timestamp3,
                vec![attestation2],
                &organization,
                DisclosureStatus::Success,
                DisclosureType::Regular,
            )
            .await
            .unwrap();

        // Data has been shared with RP
        assert!(storage.did_share_data_with_relying_party(&organization).await.unwrap());

        storage.delete_attestation(timestamp2, attestation1_id).await.unwrap();

        // Fetch and verify events are sorted descending by timestamp
        assert_eq!(
            storage
                .fetch_wallet_events()
                .await
                .unwrap()
                .iter()
                .map(|event| event.timestamp())
                .collect_vec(),
            vec![&timestamp1, &timestamp1, &timestamp2, &timestamp3, &timestamp4]
        );
    }

    async fn find_revocation_status(db: &impl ConnectionTrait, attestation_copy_id: Uuid) -> Option<RevocationStatus> {
        attestation_copy::Entity::find_by_id(attestation_copy_id)
            .select_only()
            .column(attestation_copy::Column::RevocationStatus)
            .into_tuple::<Option<String>>()
            .one(db)
            .await
            .unwrap()
            .flatten()
            .map(|s| s.parse().unwrap())
    }

    #[tokio::test]
    async fn test_fetch_all_revocation_info_and_update_status() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        let state = storage.state().await.unwrap();
        assert!(matches!(state, StorageState::Opened));

        insert_sd_jwt_credential(&mut storage, "sd_jwt_key_id", Utc::now(), 2).await;

        let revocation_info = storage
            .fetch_all_revocation_info(&MockTimeGenerator::default())
            .await
            .unwrap();
        assert_eq!(2, revocation_info.len());

        let revocation_info = revocation_info.first().unwrap();
        assert_eq!(StatusClaim::new_mock(), revocation_info.status_claim);
        assert_eq!(Format::SdJwt, revocation_info.format);

        assert_eq!(
            None,
            find_revocation_status(
                storage.database().unwrap().connection(),
                revocation_info.attestation_copy_id,
            )
            .await
        );

        storage
            .update_revocation_statuses(vec![(revocation_info.attestation_copy_id, RevocationStatus::Valid)])
            .await
            .unwrap();

        assert_eq!(
            Some(RevocationStatus::Valid),
            find_revocation_status(
                storage.database().unwrap().connection(),
                revocation_info.attestation_copy_id,
            )
            .await
        );

        // fetch_all_revocation_info should not return revocation info for attestations that have been revoked
        storage
            .update_revocation_statuses(vec![(revocation_info.attestation_copy_id, RevocationStatus::Revoked)])
            .await
            .unwrap();
        let revocation_info = storage
            .fetch_all_revocation_info(&MockTimeGenerator::default())
            .await
            .unwrap();
        assert_eq!(1, revocation_info.len());

        // fetch_all_revocation_info should not return revocation info for attestations that are not yet valid
        let revocation_info = storage
            .fetch_all_revocation_info(&MockTimeGenerator::epoch())
            .await
            .unwrap();
        assert!(revocation_info.is_empty());

        // fetch_all_revocation_info should not return revocation info for attestations that are expired
        let revocation_info = storage
            .fetch_all_revocation_info(&MockTimeGenerator::new(Utc::now() + Duration::days(366)))
            .await
            .unwrap();
        assert!(revocation_info.is_empty());
    }

    async fn insert_sd_jwt_credential(
        storage: &mut MockHardwareDatabaseStorage,
        key_identifier: &str,
        timestamp: DateTime<Utc>,
        copies: usize,
    ) -> (Uuid, DecodedSdJwt) {
        let sd_jwt = DecodedSdJwt::try_from(
            SignedSdJwt::pid_example(&ISSUER_KEY, &PublicKeyRef::from(SigningKey::generate().verifying_key()))
                .into_verified(),
        )
        .unwrap();

        let issued_copies = IssuedCredentialCopies::SdJwt(vec_nonempty![
            SdJwtCopy { key_identifier: key_identifier.to_string(), sd_jwt: sd_jwt.clone() }; copies
        ]);

        storage
            .insert_credentials(
                timestamp,
                vec![(
                    CredentialWithMetadata::new(
                        issued_copies,
                        CredentialContents::from_sd_jwt(sd_jwt.clone()).unwrap(),
                        NormalizedTypeMetadata::nl_pid_example().extended_vcts(),
                        IssuedCredentialMetadata::nl_pid_example(),
                        IssuerRegistration::new_mock(),
                    ),
                    AttestationPresentation::new_mock(),
                )],
            )
            .await
            .expect("Could not insert credential");

        let copy = storage
            .fetch_unique_attestations()
            .await
            .expect("Could not fetch unique attestations")
            .into_iter()
            .find(|a| a.attestation.key_identifier == key_identifier)
            .expect("Should find the inserted attestation");

        let StoredAttestation::SdJwt(sd_jwt) = copy.attestation.data else {
            panic!("Should be SdJwt");
        };

        (copy.attestation_id, sd_jwt)
    }

    #[tokio::test]
    async fn test_fetch_key_identifiers_by_attestation_id() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        // An unknown attestation ID should yield nothing.
        let unknown_id = uuid::Uuid::new_v4();
        assert!(
            storage
                .fetch_credential_kind_and_key_identifiers_by_attestation_id(unknown_id)
                .await
                .expect("Could not fetch key identifiers")
                .is_none()
        );

        let (attestation_id, _) = insert_sd_jwt_credential(&mut storage, "test_key_id", Utc::now(), 1).await;

        let (credential_kind, key_identifiers) = storage
            .fetch_credential_kind_and_key_identifiers_by_attestation_id(attestation_id)
            .await
            .expect("Could not fetch key identifiers")
            .expect("Should have found the attestation");

        assert_eq!(Format::SdJwt, credential_kind.format);
        assert_eq!("urn:example:pid:nl:1", &credential_kind.attestation_type);

        assert_eq!(key_identifiers, vec!["test_key_id".to_string()]);
    }

    #[tokio::test]
    async fn test_delete_attestation() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        let (attestation_id, _) = insert_sd_jwt_credential(&mut storage, "test_key_id", Utc::now(), 1).await;

        // Manually crate and store a disclosure event linked to the attestation.
        let mut disclosed_attestation = AttestationPresentation::new_mock();
        disclosed_attestation.identity = AttestationIdentity::Fixed { id: attestation_id };
        storage
            .log_disclosure_event(
                Utc::now(),
                vec![disclosed_attestation],
                &Organization::new_mock(),
                DisclosureStatus::Success,
                DisclosureType::Regular,
            )
            .await
            .expect("Could not log disclosure event");

        // Both the issuance event and the disclosure event should be linked to the attestation.
        let events_before_deletion = storage
            .fetch_wallet_events_by_attestation_id(attestation_id)
            .await
            .expect("Could not fetch wallet events");
        assert_eq!(events_before_deletion.len(), 2);
        assert_matches!(events_before_deletion[0], WalletEvent::Disclosure { .. });
        assert_matches!(events_before_deletion[1], WalletEvent::Issuance { .. });

        storage
            .delete_attestation(Utc::now(), attestation_id)
            .await
            .expect("Could not delete attestation");

        // The attestation and its copies should be gone.
        assert!(
            storage
                .fetch_unique_attestations()
                .await
                .expect("Could not fetch attestations")
                .is_empty()
        );
        assert!(
            storage
                .fetch_credential_kind_and_key_identifiers_by_attestation_id(attestation_id)
                .await
                .expect("Could not fetch key identifiers")
                .is_none()
        );

        // Both events should still exist but be unlinked from the attestation.
        // In addition, there will be a deletion event.
        let events_after_deletion = storage
            .fetch_wallet_events()
            .await
            .expect("Could not fetch wallet events");
        assert_eq!(events_after_deletion.len(), 3);
        assert_matches!(events_after_deletion[1], WalletEvent::Disclosure { .. });
        let WalletEvent::Deletion {
            attestation: deleted, ..
        } = &events_after_deletion[0]
        else {
            panic!("should have been a deletion event");
        };
        let WalletEvent::Issuance {
            attestation: issued, ..
        } = &events_after_deletion[2]
        else {
            panic!("should have been an issuance event");
        };

        // The issuance and deletion events will contain identical attestation payloads.
        assert_eq!(*issued, *deleted);

        // No events are linked anymore to the deleted attestation.
        let events_by_attestation = storage
            .fetch_wallet_events_by_attestation_id(attestation_id)
            .await
            .expect("Could not fetch wallet events");
        assert!(events_by_attestation.is_empty());
    }

    #[tokio::test]
    async fn test_delete_attestation_uses_most_recent_presentation() {
        let mut storage = MockHardwareDatabaseStorage::open_in_memory().await;

        let (attestation_id, _) = insert_sd_jwt_credential(&mut storage, "test_key_id", Utc::now(), 1).await;

        // Create a renewed presentation, distinguishable from the original by its attestation_type.
        let mut renewed_presentation = AttestationPresentation::new_mock();
        renewed_presentation.identity = AttestationIdentity::Fixed { id: attestation_id };
        renewed_presentation.attestation_type = "mock_renewed".to_string();

        let sd_jwt = DecodedSdJwt::try_from(
            SignedSdJwt::pid_example(&ISSUER_KEY, &PublicKeyRef::from(SigningKey::generate().verifying_key()))
                .into_verified(),
        )
        .unwrap();
        let contents = CredentialContents::from_sd_jwt(sd_jwt.clone()).unwrap();
        let issued_copies = IssuedCredentialCopies::SdJwt(vec_nonempty![SdJwtCopy {
            key_identifier: "renewed_key_id".to_string(),
            sd_jwt,
        }]);

        storage
            .update_credentials(
                Utc::now(),
                vec![(
                    CredentialWithMetadata::new(
                        issued_copies,
                        contents,
                        Vec::<String>::new(),
                        IssuedCredentialMetadata::nl_pid_example(),
                        IssuerRegistration::new_mock(),
                    ),
                    renewed_presentation.clone(),
                )],
            )
            .await
            .expect("Could not update credentials");

        storage
            .delete_attestation(Utc::now(), attestation_id)
            .await
            .expect("Could not delete attestation");

        let events = storage
            .fetch_wallet_events()
            .await
            .expect("Could not fetch wallet events");

        let WalletEvent::Deletion {
            attestation: deleted, ..
        } = &events[0]
        else {
            panic!("Expected deletion event");
        };

        // The deletion event should reference the renewed presentation, not the original.
        assert_eq!(**deleted, renewed_presentation);
    }

    #[rstest]
    // Rule 1: Valid if one copy is Valid
    #[case(vec![Some(RevocationStatus::Valid)], Some(RevocationStatus::Valid))]
    #[case(vec![Some(RevocationStatus::Valid), Some(RevocationStatus::Revoked)], Some(RevocationStatus::Valid))]
    #[case(vec![Some(RevocationStatus::Valid), Some(RevocationStatus::Undetermined)], Some(RevocationStatus::Valid))]
    #[case(vec![Some(RevocationStatus::Valid), Some(RevocationStatus::Corrupted)], Some(RevocationStatus::Valid))]
    #[case(vec![Some(RevocationStatus::Revoked), Some(RevocationStatus::Valid), Some(RevocationStatus::Undetermined)], Some(RevocationStatus::Valid)
    )]
    #[case(vec![Some(RevocationStatus::Corrupted), Some(RevocationStatus::Valid), None], Some(RevocationStatus::Valid))]
    // Rule 2: Invalid if one copy is Invalid and no copy is Valid
    #[case(vec![Some(RevocationStatus::Revoked)], Some(RevocationStatus::Revoked))]
    #[case(vec![Some(RevocationStatus::Revoked), Some(RevocationStatus::Undetermined)], Some(RevocationStatus::Revoked)
    )]
    #[case(vec![Some(RevocationStatus::Revoked), Some(RevocationStatus::Corrupted)], Some(RevocationStatus::Revoked))]
    #[case(vec![Some(RevocationStatus::Corrupted), Some(RevocationStatus::Revoked), None], Some(RevocationStatus::Revoked)
    )]
    #[case(vec![Some(RevocationStatus::Undetermined), Some(RevocationStatus::Revoked), Some(RevocationStatus::Corrupted)], Some(RevocationStatus::Revoked)
    )]
    // Rule 3: Undetermined if one copy is Undetermined and no copy is Valid | Invalid
    #[case(vec![Some(RevocationStatus::Undetermined)], Some(RevocationStatus::Undetermined))]
    #[case(vec![Some(RevocationStatus::Undetermined), Some(RevocationStatus::Corrupted)], Some(RevocationStatus::Undetermined)
    )]
    #[case(vec![Some(RevocationStatus::Corrupted), Some(RevocationStatus::Undetermined), None], Some(RevocationStatus::Undetermined)
    )]
    #[case(vec![Some(RevocationStatus::Undetermined), Some(RevocationStatus::Undetermined)], Some(RevocationStatus::Undetermined)
    )]
    // Rule 4: Corrupted if all copies are Corrupted
    #[case(vec![Some(RevocationStatus::Corrupted)], Some(RevocationStatus::Corrupted))]
    #[case(vec![Some(RevocationStatus::Corrupted), Some(RevocationStatus::Corrupted)], Some(RevocationStatus::Corrupted)
    )]
    // None when status hasn't been checked yet
    #[case(vec![None], None)]
    #[case(vec![None, None], None)]
    #[case(vec![None, Some(RevocationStatus::Corrupted)], Some(RevocationStatus::Corrupted))]
    #[case(vec![Some(RevocationStatus::Undetermined), None, None], Some(RevocationStatus::Undetermined))]
    // Empty vec edge case
    #[case(vec![], None)]
    fn test_determine_revocation_status(
        #[case] input: Vec<Option<RevocationStatus>>,
        #[case] expected: Option<RevocationStatus>,
    ) {
        let result = determine_revocation_status(&input);
        assert_eq!(result, expected);
    }
}
