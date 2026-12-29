use std::assert_matches;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::io::ErrorKind;
use std::num::NonZeroUsize;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::SystemTime;

use attestation_types::status_claim::StatusClaim;
use attestation_types::status_claim::StatusListClaim;
use chrono::DateTime;
use chrono::Utc;
use cose::CborIntMap;
use cose::UnverifiedCose;
use coset::CoseSign1;
use coset::TaggedCborSerializable;
use crypto::keys::EcdsaKey;
use crypto::keys::PublicKey;
use crypto::server_keys::KeyPair;
use crypto::server_keys::generate::Ca;
use crypto::utils::random_string;
use db_test::DbName;
use db_test::DbSetup;
use db_test::connection_from_url;
use futures::future::try_join_all;
use itertools::Itertools;
use jwt::DEFAULT_VALIDATION;
use p256::ecdsa::SigningKey;
use rstest::rstest;
use sea_orm::DatabaseConnection;
use sea_orm::EntityTrait;
use sea_orm::JoinType;
use sea_orm::QueryFilter;
use sea_orm::QueryOrder;
use sea_orm::QuerySelect;
use sea_orm::RelationTrait;
use sea_orm::sea_query::Expr;
use status_lists::ExternalId;
use status_lists::config::StatusListConfig;
use status_lists::entity::attestation_batch;
use status_lists::entity::attestation_batch_list_indices;
use status_lists::entity::attestation_group;
use status_lists::entity::status_list;
use status_lists::entity::status_list_item;
use status_lists::postgres::PostgresStatusListService;
use status_lists::postgres::RevokeAll;
use status_lists::publish::PublishDir;
use tempfile::TempDir;
use token_status_list::status_list::Bits;
use token_status_list::status_list::StatusList;
use token_status_list::status_list::StatusType;
use token_status_list::status_list_cwt::StatusListCwtClaims;
use token_status_list::status_list_jwt::StatusListJwt;
use token_status_list::status_list_jwt::TOKEN_STATUS_LIST_JWT_TYP;
use token_status_list::status_list_service::ObtainClaimError;
use token_status_list::status_list_service::StatusListService;
use token_status_list::status_list_token::StatusListTokenClaims;
use tokio::task::AbortHandle;
use tokio::time::error::Elapsed;
use utils::date_time_seconds::DateTimeSeconds;
use utils::generator::TimeGenerator;
use utils::num::NonZeroU31;
use utils::num::U31;
use uuid::Uuid;

#[derive(Clone, Default)]
struct RevokeAllBool(Arc<AtomicBool>);

impl RevokeAll for RevokeAllBool {
    type Error = !;

    async fn is_revoked_all(&self) -> Result<bool, Self::Error> {
        Ok(self.0.load(Ordering::Relaxed))
    }
}

async fn create_status_list_service(
    ca: &Ca,
    connection: &DatabaseConnection,
    list_size: i32,
    create_threshold: i32,
    ttl: Option<Duration>,
    publish_dir: &TempDir,
) -> anyhow::Result<(
    String,
    StatusListConfig<SigningKey>,
    RevokeAllBool,
    PostgresStatusListService<SigningKey, RevokeAllBool>,
)> {
    let attestation_group = random_string(20);
    let config = StatusListConfig {
        list_size: NonZeroU31::try_new(list_size)?,
        create_threshold: U31::try_new(create_threshold)?,
        expiry: Duration::from_secs(3600),
        refresh_threshold: Duration::from_secs(600),
        ttl,
        base_url: "https://example.com/tsl/".parse()?,
        context_path: attestation_group.clone(),
        publish_dir: PublishDir::try_new(publish_dir.path().to_path_buf())?,
        key_pair: ca.generate_issuer_status_list_mock()?,
    };
    let revoke_all = RevokeAllBool::default();
    let service = PostgresStatusListService::try_new(
        &attestation_group,
        connection.clone(),
        config.clone(),
        revoke_all.clone(),
    )
    .await?;
    try_join_all(service.initialize_lists().await?).await?;

    Ok((attestation_group, config, revoke_all, service))
}

async fn recreate_status_list_service(
    connection: &DatabaseConnection,
    attestation_group: &str,
    config: StatusListConfig<SigningKey>,
    revoke_all: RevokeAllBool,
) -> anyhow::Result<PostgresStatusListService<SigningKey, RevokeAllBool>> {
    let service = PostgresStatusListService::try_new(attestation_group, connection.clone(), config, revoke_all).await?;
    try_join_all(service.initialize_lists().await?).await?;

    Ok(service)
}

/// Clean publish dir such that all files are deleted and the lock files are truncated
async fn clean_publish_dir(path: PathBuf) {
    tokio::task::spawn_blocking(move || {
        for entry in std::fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.extension() == Some(OsStr::new("lock")) {
                // Lock files always need to be intact (otherwise the lock cannot be guaranteed).
                // Truncating it, instead of deleting the file
                std::fs::write(path, "").unwrap();
            } else {
                std::fs::remove_file(path).unwrap();
            }
        }
    })
    .await
    .unwrap();
}

async fn attestation_group_id(connection: &DatabaseConnection, name: &str) -> i16 {
    attestation_group::Entity::find()
        .select_only()
        .column(attestation_group::Column::Id)
        .filter(attestation_group::COLUMN.name.eq(name))
        .into_tuple()
        .one(connection)
        .await
        .unwrap()
        .unwrap()
}

async fn assert_status_list_items(
    connection: &DatabaseConnection,
    list: &status_list::Model,
    available: i32,
    size: i32,
    next_sequence_no: i64,
    deleted_items: bool,
) -> Vec<status_list_item::Model> {
    assert_eq!(list.available, available);
    assert_eq!(list.size, size);
    assert_eq!(list.next_sequence_no, next_sequence_no);

    let items = status_list_item::Entity::find()
        .filter(status_list_item::COLUMN.status_list_id.eq(list.id))
        .order_by_asc(status_list_item::COLUMN.sequence_no)
        .all(connection)
        .await
        .unwrap();

    if deleted_items {
        assert_eq!(items.len(), 0);
        return Vec::new();
    }

    assert_eq!(items.len(), size as usize);
    assert_eq!(
        items.iter().map(|item| item.sequence_no).collect::<Vec<_>>(),
        ((next_sequence_no - i64::from(size))..next_sequence_no).collect::<Vec<_>>(),
    );

    let mut indices = items.iter().map(|item| item.index).collect::<Vec<_>>();
    indices.sort();
    assert_eq!(indices, (0..size).collect::<Vec<_>>());

    items
}

async fn assert_empty_published_list(ca: &Ca, config: &StatusListConfig<SigningKey>, list: &status_list::Model) {
    assert_published_list(ca, config, list, vec![]).await
}

async fn assert_published_list(
    ca: &Ca,
    config: &StatusListConfig<SigningKey>,
    list: &status_list::Model,
    revoked: impl IntoIterator<Item = usize>,
) {
    let external_id = ExternalId::try_from(list.external_id.to_string()).unwrap();
    let verifying_key = config.key_pair.verifying_key().await.unwrap();

    let jwt_path = config.publish_dir.jwt_path(&external_id);
    let status_list_jwt = tokio::fs::read_to_string(jwt_path)
        .await
        .unwrap()
        .parse::<StatusListJwt>()
        .unwrap();
    let (header, jwt_claims) = status_list_jwt
        .as_ref()
        .parse_and_verify_against_trust_anchors(
            &ca.to_trust_anchors(),
            &TimeGenerator,
            None,
            DEFAULT_VALIDATION.to_owned(),
        )
        .unwrap();
    assert_eq!(header.inner().typ, TOKEN_STATUS_LIST_JWT_TYP);
    let jwt_claims = StatusListTokenClaims::from(jwt_claims);

    // `from_tagged_slice` requires the `COSE_Sign1_Tagged` (CBOR tag 18) form
    let cwt_path = config.publish_dir.cwt_path(&external_id);
    let status_list_cwt = UnverifiedCose::<CoseSign1, CborIntMap<StatusListCwtClaims>>::try_new(
        CoseSign1::from_tagged_slice(&tokio::fs::read(cwt_path).await.unwrap()).unwrap(),
    )
    .unwrap();
    let CborIntMap(cwt_claims) = status_list_cwt
        .verify_and_parse(&PublicKey::from(verifying_key))
        .unwrap();
    let cwt_claims = StatusListTokenClaims::from(cwt_claims);

    // Both tokens are signed from the same claims
    assert_eq!(jwt_claims.iat, cwt_claims.iat);

    let revoked = revoked.into_iter().collect_vec();
    for claims in [&jwt_claims, &cwt_claims] {
        assert_published_claims(config, list, &revoked, claims);
    }
}

fn assert_published_claims(
    config: &StatusListConfig<SigningKey>,
    list: &status_list::Model,
    revoked: &[usize],
    claims: &StatusListTokenClaims,
) {
    let bits = *claims.status_list.bits();
    assert_eq!(bits, Bits::One);
    assert_eq!(claims.ttl, config.ttl);

    // Expiry should be less than configured in since time has increased
    let expiry_from_now = claims.exp.expect("expiry should be set") - Utc::now();
    assert_eq!(
        expiry_from_now
            .to_std()
            .expect("expiry should be in future")
            .saturating_sub(config.expiry),
        Duration::ZERO
    );

    let published = claims.status_list.unpack();
    let mut expected = StatusList::new_aligned(list.size as usize, bits);
    for index in revoked {
        expected.insert(*index, StatusType::Invalid);
    }
    assert_eq!(published, expected);
}

async fn modified_timestamp(path: &Path) -> Option<SystemTime> {
    match tokio::fs::metadata(path).await {
        Ok(metadata) => Some(metadata.modified().unwrap()),
        Err(err) if err.kind() == ErrorKind::NotFound => None,
        Err(err) => panic!("Could not read path: {err}"),
    }
}

async fn wait_for_refresh<P, F>(path: P, start_refresh_job: F) -> Result<(), Elapsed>
where
    P: AsRef<Path>,
    F: FnOnce() -> AbortHandle,
{
    let before = modified_timestamp(path.as_ref()).await;
    let handle = start_refresh_job();

    let result = tokio::time::timeout(Duration::from_secs(3), async {
        let mut interval = tokio::time::interval(Duration::from_millis(100));
        loop {
            interval.tick().await;

            let current = modified_timestamp(path.as_ref()).await;

            if current != before {
                break;
            }
        }
    })
    .await;

    handle.abort();

    result
}

async fn fetch_status_list(connection: &DatabaseConnection, type_id: i16) -> Vec<status_list::Model> {
    status_list::Entity::find()
        .filter(status_list::COLUMN.attestation_group_id.eq(type_id))
        .order_by_asc(status_list::COLUMN.next_sequence_no)
        .all(connection)
        .await
        .unwrap()
}

async fn update_availability_of_status_list(connection: &DatabaseConnection, type_id: i16, availability: i32) {
    // Make second list empty
    let result = status_list::Entity::update_many()
        .col_expr(status_list::COLUMN.available, Expr::value(availability))
        .filter(status_list::COLUMN.attestation_group_id.eq(type_id))
        .exec(connection)
        .await
        .unwrap();
    match result.rows_affected {
        0 => panic!(
            "Not updated availability of status list for attestation group {}",
            type_id
        ),
        1 => (),
        no => panic!("Updated {} status lists for attestation group {}", no, type_id),
    }
}

async fn fetch_attestation_batches(
    connection: &DatabaseConnection,
    status_lists: &[status_list::Model],
) -> Vec<(attestation_batch::Model, Vec<attestation_batch_list_indices::Model>)> {
    let ids = status_lists.iter().map(|list| list.id);
    attestation_batch::Entity::find()
        .join_rev(
            JoinType::LeftJoin,
            attestation_batch_list_indices::Relation::AttestationBatch.def(),
        )
        .select_with(attestation_batch_list_indices::Entity)
        .filter(attestation_batch_list_indices::COLUMN.status_list_id.is_in(ids))
        .order_by_asc(attestation_batch_list_indices::COLUMN.status_list_id)
        .all(connection)
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_service_initializes_and_republishes_status_lists() {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create().await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, _, service) =
        create_status_list_service(&ca, &connection, 10, 1, None, &publish_dir)
            .await
            .unwrap();

    // Check if attestation group is correctly created
    let attestation_group = attestation_group::Entity::find()
        .filter(attestation_group::COLUMN.name.eq(attestation_group))
        .one(&connection)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(attestation_group.next_sequence_no, 10);

    // Check if status lists are correctly initialized
    let db_lists = fetch_status_list(&connection, attestation_group.id).await;
    assert_eq!(db_lists.len(), 1);
    assert_status_list_items(&connection, &db_lists[0], 10, 10, 10, false).await;
    assert_empty_published_list(&ca, &config, &db_lists[0]).await;

    // Clean published files and start refresh job
    let path = publish_dir.path().join(format!("{}.jwt", db_lists[0].external_id));
    clean_publish_dir(publish_dir.path().to_path_buf()).await;
    wait_for_refresh(path, || service.start_refresh_job()).await.unwrap();

    // Check if status lists are correctly republished
    let db_lists = fetch_status_list(&connection, attestation_group.id).await;
    assert_eq!(db_lists.len(), 1);
    assert_empty_published_list(&ca, &config, &db_lists[0]).await;

    // Check republish
    service.republish_all(true).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_service_initializes_schedule_housekeeping_empty() {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create().await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, revoke_all, _) =
        create_status_list_service(&ca, &connection, 5, 2, None, &publish_dir)
            .await
            .unwrap();

    let type_id = attestation_group_id(&connection, &attestation_group).await;

    // Make list empty
    update_availability_of_status_list(&connection, type_id, 0).await;

    // Recreate list with large list size
    let config = StatusListConfig {
        list_size: 6.try_into().unwrap(),
        ..config
    };
    let _ = recreate_status_list_service(&connection, &attestation_group, config, revoke_all).await;

    // Old list should be empty and new list should be created
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 2);
    assert_status_list_items(&connection, &db_lists[0], 0, 5, 5, true).await;
    assert_status_list_items(&connection, &db_lists[1], 6, 6, 11, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_service_initializes_schedule_housekeeping_almost_empty() {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create().await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, revoke_all, _) =
        create_status_list_service(&ca, &connection, 5, 2, None, &publish_dir)
            .await
            .unwrap();

    let type_id = attestation_group_id(&connection, &attestation_group).await;

    // Make list almost empty
    update_availability_of_status_list(&connection, type_id, 1).await;

    // Recreate list with large list size
    let config = StatusListConfig {
        list_size: 7.try_into().unwrap(),
        ..config
    };
    let _ = recreate_status_list_service(&connection, &attestation_group, config, revoke_all).await;

    // New list should be created, but old one still has available items
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 2);
    assert_status_list_items(&connection, &db_lists[0], 1, 5, 5, false).await;
    assert_status_list_items(&connection, &db_lists[1], 7, 7, 12, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_service_initializes_schedule_housekeeping_full() {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create().await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, revoke_all, _) =
        create_status_list_service(&ca, &connection, 5, 2, None, &publish_dir)
            .await
            .unwrap();

    let type_id = attestation_group_id(&connection, &attestation_group).await;

    // Recreate list with large list size
    let _ = recreate_status_list_service(&connection, &attestation_group, config, revoke_all).await;

    // Full list should still be same
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 1);
    assert_status_list_items(&connection, &db_lists[0], 5, 5, 5, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_service_create_status_claims() {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create().await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, _, service) =
        create_status_list_service(&ca, &connection, 9, 5, None, &publish_dir)
            .await
            .unwrap();

    let type_id = attestation_group_id(&connection, &attestation_group).await;
    update_availability_of_status_list(&connection, type_id, 8).await;

    // Obtain claims for attestation batch
    let batch_id = Uuid::new_v4();
    let expiration_date: DateTimeSeconds = Utc::now().into();
    let (claims, tasks) = service
        .obtain_status_claims_and_scheduled_tasks(batch_id, Some(expiration_date), 2.try_into().unwrap())
        .await
        .unwrap();
    assert_eq!(tasks.len(), 0);

    // Check if database is correctly updated
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 1); // No new list creation scheduled
    let db_list_items = assert_status_list_items(&connection, &db_lists[0], 6, 9, 9, false).await;

    // Check if claims matches config and database
    assert_eq!(claims.len(), 2.try_into().unwrap());
    assert_matches!(&claims[0], StatusClaim::StatusList(list) if *list == StatusListClaim {
        idx: db_list_items[1].index as u32,
        uri: config.base_url.join_base_url(&attestation_group).join(&db_lists[0].external_id),
    });
    assert_matches!(&claims[1], StatusClaim::StatusList(list) if *list == StatusListClaim {
        idx: db_list_items[2].index as u32,
        uri: config.base_url.join_base_url(&attestation_group).join(&db_lists[0].external_id),
    });

    // Check if database attestation batch is correctly stored
    let db_attestations = fetch_attestation_batches(&connection, &db_lists).await;
    assert_eq!(db_attestations.len(), 1);

    let db_attestation = &db_attestations[0].0;
    assert_eq!(db_attestation.batch_id, batch_id);
    assert_eq!(
        db_attestation.expiration_date,
        Some(DateTime::from(expiration_date).date_naive())
    );
    assert!(!db_attestation.is_revoked);

    let db_list_indices = &db_attestations[0].1;
    assert_eq!(db_list_indices.len(), 1);
    assert_eq!(db_list_indices[0].status_list_id, db_lists[0].id);
    assert_eq!(
        db_list_indices[0].indices,
        vec![db_list_items[1].index, db_list_items[2].index]
    );

    // Obtaining status claims with the same batch_id should result in an error.

    let error = service
        .obtain_status_claims_and_scheduled_tasks(batch_id, Some(expiration_date), NonZeroUsize::MIN)
        .await
        .expect_err("obtaining status claims with a batch_id that already exists should fail");

    assert_matches!(error, ObtainClaimError::BatchIdExists(existing_batch_id) if existing_batch_id == batch_id);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_service_create_status_claims_creates_in_flight_if_needed() {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create().await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, _, service) =
        create_status_list_service(&ca, &connection, 8, 1, None, &publish_dir)
            .await
            .unwrap();

    let type_id = attestation_group_id(&connection, &attestation_group).await;
    update_availability_of_status_list(&connection, type_id, 1).await;

    // Fetch items of current list now, since they will be deleted
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 1);
    let db_old_list_items = assert_status_list_items(&connection, &db_lists[0], 1, 8, 8, false).await;

    // Obtain claims for attestation batch
    let batch_id = Uuid::new_v4();
    let (claims, tasks) = service
        .obtain_status_claims_and_scheduled_tasks(batch_id, None, 2.try_into().unwrap())
        .await
        .unwrap();
    assert_eq!(tasks.len(), 2);
    try_join_all(tasks.into_iter()).await.unwrap();

    // Check if database is correctly updated
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 2);
    assert_status_list_items(&connection, &db_lists[0], 0, 8, 8, true).await;
    assert_empty_published_list(&ca, &config, &db_lists[0]).await;
    let db_new_list_items = assert_status_list_items(&connection, &db_lists[1], 7, 8, 16, false).await;

    // Check if claims matches config and database
    assert_eq!(claims.len(), 2.try_into().unwrap());
    assert_matches!(&claims[0], StatusClaim::StatusList(list) if *list == StatusListClaim {
        idx: db_old_list_items[7].index as u32,
        uri: config.base_url.join_base_url(&attestation_group).join(&db_lists[0].external_id),
    });
    assert_matches!(&claims[1], StatusClaim::StatusList(list) if *list == StatusListClaim {
        idx: db_new_list_items[0].index as u32,
        uri: config.base_url.join_base_url(&attestation_group).join(&db_lists[1].external_id),
    });

    // Check if database attestation batch is correctly stored
    let db_attestations = fetch_attestation_batches(&connection, &db_lists).await;
    assert_eq!(db_attestations.len(), 1);

    let db_attestation = &db_attestations[0].0;
    assert_eq!(db_attestation.batch_id, batch_id);
    assert_eq!(db_attestation.expiration_date, None);
    assert!(!db_attestation.is_revoked);

    let db_list_indices = &db_attestations[0].1;
    assert_eq!(db_list_indices.len(), 2);
    assert_eq!(db_list_indices[0].status_list_id, db_lists[0].id);
    assert_eq!(db_list_indices[0].indices, vec![db_old_list_items[7].index]);
    assert_eq!(db_list_indices[1].status_list_id, db_lists[1].id);
    assert_eq!(db_list_indices[1].indices, vec![db_new_list_items[0].index]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_service_create_status_claims_concurrently() {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create().await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, _, service) =
        create_status_list_service(&ca, &connection, 24, 2, None, &publish_dir)
            .await
            .unwrap();

    let type_id = attestation_group_id(&connection, &attestation_group).await;

    // Obtain claims for multiple attestation batches
    let concurrent = 7;
    let num_copies = 3.try_into().unwrap();
    let claims_per_batch =
        try_join_all((0..concurrent).map(|_| service.obtain_status_claims(Uuid::new_v4(), None, num_copies)))
            .await
            .unwrap();

    // Check if claims matches the database
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 1); // No new list creation scheduled
    let mut db_list_items = assert_status_list_items(&connection, &db_lists[0], 3, 24, 24, false).await;

    let url = config
        .base_url
        .join_base_url(&attestation_group)
        .join(&db_lists[0].external_id);
    let db_claims = db_list_items
        .drain(0..(concurrent * num_copies.get()))
        .map(|item| {
            StatusClaim::StatusList(StatusListClaim {
                idx: item.index as u32,
                uri: url.clone(),
            })
        })
        .collect::<HashSet<_>>();
    assert_eq!(db_list_items.len(), 3);

    let claims = claims_per_batch.into_iter().flatten().collect::<HashSet<_>>();
    assert_eq!(claims, db_claims);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_service_revoke_attestation_batches_multiple_lists() {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create().await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, revoke_all, _) =
        create_status_list_service(&ca, &connection, 4, 1, Some(Duration::from_secs(300)), &publish_dir)
            .await
            .unwrap();

    let type_id = attestation_group_id(&connection, &attestation_group).await;

    // Ensure we have two lists and change list size for new list
    update_availability_of_status_list(&connection, type_id, 1).await;
    let config = StatusListConfig {
        list_size: 10.try_into().unwrap(),
        ..config
    };
    let service = recreate_status_list_service(&connection, attestation_group.as_ref(), config.clone(), revoke_all)
        .await
        .unwrap();

    // Create status claims for attestation
    let batch_id = Uuid::new_v4();
    let claims = service
        .obtain_status_claims(batch_id, None, 3.try_into().unwrap())
        .await
        .unwrap();

    // Revoke all attestation
    service.revoke_attestation_batches(vec![batch_id]).await.unwrap();

    // Check if published list matches database
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 2);

    let list_urls = db_lists
        .iter()
        .map(|list| {
            config
                .base_url
                .join_base_url(&attestation_group)
                .join(&list.external_id)
        })
        .collect::<Vec<_>>();
    assert_published_list(
        &ca,
        &config,
        &db_lists[0],
        claims.iter().filter_map(|claim| match claim {
            StatusClaim::StatusList(list) if list_urls[0] == list.uri => Some(list.idx as usize),
            _ => None,
        }),
    )
    .await;
    assert_published_list(
        &ca,
        &config,
        &db_lists[1],
        claims.into_iter().filter_map(|claim| match claim {
            StatusClaim::StatusList(list) if list_urls[1] == list.uri => Some(list.idx as usize),
            _ => None,
        }),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_service_revoke_attestation_batches_concurrently() {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create().await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, _, service) =
        create_status_list_service(&ca, &connection, 9, 1, None, &publish_dir)
            .await
            .unwrap();

    let type_id = attestation_group_id(&connection, &attestation_group).await;

    // Obtain claims for multiple attestation batches
    let concurrent = 7;
    let batch_ids = (0..concurrent).map(|_| Uuid::new_v4()).collect_vec();
    let claims_per_batch = try_join_all(
        batch_ids
            .iter()
            .copied()
            .map(|batch_id| service.obtain_status_claims(batch_id, None, NonZeroUsize::MIN)),
    )
    .await
    .unwrap();

    // Revoke concurrently
    try_join_all(
        batch_ids
            .into_iter()
            .map(|batch_id| service.revoke_attestation_batches(vec![batch_id])),
    )
    .await
    .unwrap();

    // Check if published list matches database
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 1);

    assert_published_list(
        &ca,
        &config,
        &db_lists[0],
        claims_per_batch.into_iter().flat_map(|claims| {
            claims.into_iter().map(|claim| match claim {
                StatusClaim::StatusList(list) => list.idx as usize,
            })
        }),
    )
    .await;
}

async fn republish_list_with_expiry(path: &Path, key_pair: &KeyPair<impl EcdsaKey>, expiry: Option<DateTime<Utc>>) {
    let token: StatusListJwt = tokio::fs::read_to_string(path).await.unwrap().parse().unwrap();
    let (_, mut claims) = token.dangerous_parse_unverified().unwrap();
    claims.exp = expiry;
    let signed = StatusListJwt::sign(claims, key_pair).await.unwrap();
    tokio::fs::write(path, signed.as_ref().serialization()).await.unwrap();
    let lock_path = path.with_extension("lock");
    tokio::fs::write(&lock_path, []).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
#[rstest]
#[case(None)]
#[case(Some(Utc::now()))]
async fn test_service_refresh_status_list_if_expired(#[case] expiry: Option<DateTime<Utc>>) {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create().await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, _, service) =
        create_status_list_service(&ca, &connection, 3, 1, None, &publish_dir)
            .await
            .unwrap();

    let type_id = attestation_group_id(&connection, &attestation_group).await;
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 1);

    let path = publish_dir.path().join(format!("{}.jwt", db_lists[0].external_id));
    republish_list_with_expiry(&path, &config.key_pair, expiry).await;

    wait_for_refresh(path, || service.start_refresh_job()).await.unwrap();
    assert_published_list(&ca, &config, &db_lists[0], []).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_service_refresh_status_list_if_cwt_missing() {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create().await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, _, service) =
        create_status_list_service(&ca, &connection, 3, 1, None, &publish_dir)
            .await
            .unwrap();

    let type_id = attestation_group_id(&connection, &attestation_group).await;
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 1);

    // Simulate a list published before the CWT format was supported
    let path = publish_dir.path().join(format!("{}.cwt", db_lists[0].external_id));
    tokio::fs::remove_file(&path).await.unwrap();
    tokio::fs::write(path.with_extension("lock"), []).await.unwrap();

    wait_for_refresh(path, || service.start_refresh_job()).await.unwrap();
    assert_published_list(&ca, &config, &db_lists[0], []).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_service_republish_status_list_with_revoke_all_set() {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create().await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, revoke_all, service) =
        create_status_list_service(&ca, &connection, 5, 1, None, &publish_dir)
            .await
            .unwrap();

    // Check if status lists are correctly initialized
    let type_id = attestation_group_id(&connection, &attestation_group).await;
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 1);
    assert_status_list_items(&connection, &db_lists[0], 5, 5, 5, false).await;

    // Create status claims for attestation
    let batch_id = Uuid::new_v4();
    service
        .obtain_status_claims(batch_id, None, NonZeroUsize::MIN)
        .await
        .unwrap();

    // Set revoke all
    revoke_all.0.store(true, Ordering::Relaxed);

    // Revoke all attestation to republish list
    service.revoke_attestation_batches(vec![batch_id]).await.unwrap();

    // Check if published list only contains invalid statuses
    assert_published_list(&ca, &config, &db_lists[0], 0..8).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_service_new_status_list_with_revoke_all_set() {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create().await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, revoke_all, service) =
        create_status_list_service(&ca, &connection, 2, 1, None, &publish_dir)
            .await
            .unwrap();

    // Set revoke all
    revoke_all.0.store(true, Ordering::Relaxed);

    // Create status claims for attestation to create new list
    let (_, tasks) = service
        .obtain_status_claims_and_scheduled_tasks(Uuid::new_v4(), None, 2.try_into().unwrap())
        .await
        .unwrap();
    assert_eq!(tasks.len(), 2);
    try_join_all(tasks.into_iter()).await.unwrap();

    // Check if status lists are correctly initialized
    let type_id = attestation_group_id(&connection, &attestation_group).await;
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 2);
    assert_status_list_items(&connection, &db_lists[1], 2, 2, 4, false).await;

    // Check if published list only contains invalid statuses
    assert_published_list(&ca, &config, &db_lists[1], 0..8).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn test_service_revoke_all() {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let db_setup = DbSetup::create_clean_only([DbName::IssuanceServer]).await;
    let connection = connection_from_url(db_setup.status_lists_url()).await;
    let publish_dir = tempfile::tempdir().unwrap();
    let (attestation_group, config, revoke_all, _service) =
        create_status_list_service(&ca, &connection, 2, 1, None, &publish_dir)
            .await
            .unwrap();

    let type_id = attestation_group_id(&connection, &attestation_group).await;

    // Ensure we have two lists and change list size for new list
    update_availability_of_status_list(&connection, type_id, 0).await;
    let config = StatusListConfig {
        list_size: 9.try_into().unwrap(),
        ..config
    };
    let service = recreate_status_list_service(
        &connection,
        attestation_group.as_ref(),
        config.clone(),
        revoke_all.clone(),
    )
    .await
    .unwrap();

    // Check if status lists are correctly initialized
    let type_id = attestation_group_id(&connection, &attestation_group).await;
    let db_lists = fetch_status_list(&connection, type_id).await;
    assert_eq!(db_lists.len(), 2);
    assert_status_list_items(&connection, &db_lists[1], 9, 9, 11, false).await;

    // Revoke all and publish
    revoke_all.0.store(true, Ordering::Relaxed);
    service.republish_all(false).await.unwrap();

    // Check if published lists only contains invalid statuses
    assert_published_list(&ca, &config, &db_lists[0], 0..8).await;
    assert_published_list(&ca, &config, &db_lists[1], 0..16).await;

    // Switching flag should not republish (if reset is false)
    revoke_all.0.store(false, Ordering::Relaxed);
    service.republish_all(false).await.unwrap();

    // Check if published lists only contains invalid statuses
    assert_published_list(&ca, &config, &db_lists[0], 0..8).await;
    assert_published_list(&ca, &config, &db_lists[1], 0..16).await;
}
