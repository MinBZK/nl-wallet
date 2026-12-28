use std::collections::HashSet;
use std::env::VarError;
use std::fmt::Debug;
use std::hash::Hash;
use std::io::prelude::*;
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::LazyLock;
use std::thread::available_parallelism;
use std::time::Duration;

use async_dropper::AsyncDrop;
use async_dropper::AsyncDropper;
use async_trait::async_trait;
use bollard::Docker;
use bollard::errors::Error as BollardError;
use bollard::query_parameters::RemoveContainerOptionsBuilder;
use rand::RngExt;
use sea_orm::Database;
use sea_orm::DatabaseConnection;
use sea_orm::sqlx::AssertSqlSafe;
use sea_orm::sqlx::ConnectOptions;
use sea_orm::sqlx::Connection;
use sea_orm::sqlx::Encode;
use sea_orm::sqlx::Executor;
use sea_orm::sqlx::PgConnection;
use sea_orm::sqlx::Postgres;
use sea_orm::sqlx::QueryBuilder;
use sea_orm::sqlx::Row;
use sea_orm::sqlx::Type;
use sea_orm::sqlx::postgres::PgConnectOptions;
use sea_orm::sqlx::query;
use sea_orm_migration::MigratorTrait;
use strum::AsRefStr;
use strum::Display;
use strum::EnumString;
use strum::VariantArray;
use testcontainers::ImageExt;
use testcontainers::ReuseDirective;
use testcontainers::TestcontainersError;
use testcontainers::core::Mount;
use testcontainers::core::WaitFor;
use testcontainers::core::error::ClientError;
use testcontainers::runners::AsyncRunner;
use testcontainers_modules::postgres;
use tokio::net::lookup_host;
use tracing::log::LevelFilter;
use url::Url;
use xxhash_rust::xxh3::xxh3_128;

static DB_HOST: LazyLock<String> = LazyLock::new(|| std::env::var("DB_HOST").unwrap_or("localhost".to_string()));
static DB_PORT: LazyLock<u16> = LazyLock::new(|| {
    std::env::var("DB_PORT")
        .map(|text| text.parse::<u16>().expect("DB_PORT is not a u16"))
        .unwrap_or(5432)
});
static DB_USERNAME: LazyLock<String> = LazyLock::new(|| std::env::var("DB_USERNAME").unwrap_or("postgres".to_string()));
static DB_PASSWORD: LazyLock<String> = LazyLock::new(|| std::env::var("DB_PASSWORD").unwrap_or("postgres".to_string()));
static DB_DEFAULT_DATABASE: LazyLock<String> =
    LazyLock::new(|| std::env::var("DB_DEFAULT_DATABASE").unwrap_or("postgres".to_string()));
static DB_TESTCONTAINER_NAME: LazyLock<String> =
    LazyLock::new(|| std::env::var("DB_TESTCONTAINER_NAME").unwrap_or("wallet-postgres-test".to_string()));
static DB_TESTCONTAINER_IMAGE: LazyLock<String> =
    LazyLock::new(|| std::env::var("DB_TESTCONTAINER_IMAGE").unwrap_or("docker.io/library/postgres".to_string()));
static DB_TESTCONTAINER_IMAGE_TAG: LazyLock<String> =
    LazyLock::new(|| std::env::var("DB_TESTCONTAINER_IMAGE_TAG").unwrap_or("19.0-trixie".to_string()));

const DB_TESTCONTAINER_CMD_ARGS: &[&str] = &[
    "postgres",
    // Allow for more connections with larger shared buffers
    "-N",
    "768",
    "-c",
    "shared_buffers=128MB",
    // Use non-durable settings: https://www.postgresql.org/docs/current/non-durability.html
    "-c",
    "fsync=off",
    "-c",
    "synchronous_commit=off",
    "-c",
    "full_page_writes=off",
    // Minimal WAL
    "-c",
    "wal_level=minimal",
    "-c",
    "max_wal_senders=0",
];

#[derive(Default)]
struct AsyncDropPgConnection(Option<PgConnection>);

impl From<PgConnection> for AsyncDropPgConnection {
    fn from(value: PgConnection) -> Self {
        Self(Some(value))
    }
}

impl AsyncDropPgConnection {
    fn as_mut_ref(&mut self) -> &mut PgConnection {
        self.0.as_mut().unwrap()
    }

    async fn try_advisory_lock(&mut self, n: u32) -> bool {
        let row = self
            .as_mut_ref()
            .fetch_one(query("SELECT pg_try_advisory_lock($1)").bind(i64::from(n)))
            .await
            .expect("Try advisory lock failed");
        row.get(0)
    }

    async fn advisory_lock(&mut self, n: i64) -> () {
        self.as_mut_ref()
            .execute(query("SELECT pg_advisory_lock($1)").bind(n))
            .await
            .expect("Advisory lock failed");
    }

    async fn advisory_unlock(&mut self, n: i64) -> () {
        self.as_mut_ref()
            .execute(query("SELECT pg_advisory_unlock($1)").bind(n))
            .await
            .expect("Advisory unlock failed");
    }
}

#[async_trait]
impl AsyncDrop for AsyncDropPgConnection {
    async fn async_drop(&mut self) {
        if let Some(connection) = self.0.take() {
            _ = connection.close().await;
        }
    }
}

/// DbSetup is a setup of an exclusive set of databases for a test
///
/// DbSetup uses advisory locks to coordinate which tests has access to which set of databases.
/// When this struct is dropped it releases the advisory locks.
pub struct DbSetup {
    _connection: AsyncDropper<AsyncDropPgConnection>,
    connect_options: PgConnectOptions,
    index: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, AsRefStr, Display, EnumString, VariantArray)]
#[strum(serialize_all = "snake_case")]
pub enum DbName {
    IssuanceServer,
    PacfIssuanceServer,
    PidIssuer,
    VerificationServer,
    WalletProvider,
    WalletProviderAuditLog,
    AcfDemoIssuer,
}

impl DbName {
    fn advisory_lock(self) -> i64 {
        -1 - (self as i64)
    }

    fn template_url(self, connect_options: PgConnectOptions) -> Url {
        connect_options.database(self.as_ref()).to_url_lossy()
    }

    fn with_index(self, index: u32) -> String {
        format!("{self}_{index}")
    }

    fn url(self, connect_options: PgConnectOptions, index: u32) -> Url {
        connect_options.database(&self.with_index(index)).to_url_lossy()
    }
}

impl DbSetup {
    /// Create a database setup
    pub async fn create() -> Self {
        Self::create_with_clean([]).await
    }

    /// Create a database setup and clean all databases
    ///
    /// This involves dropping the database and recreating from the templates.
    pub async fn create_clean() -> Self {
        Self::create_with_clean(DbName::VARIANTS.iter().copied()).await
    }

    /// Create a database setup and only clean the databases specified
    ///
    /// This involves dropping the database and recreating from the templates.
    pub async fn create_clean_only(names: impl IntoIterator<Item = DbName>) -> Self {
        Self::create_with_clean(names).await
    }

    async fn create_with_clean(clean: impl IntoIterator<Item = DbName>) -> Self {
        // Start testcontainer when not on CI
        let (host, port) = if std::env::var("CI").is_ok() {
            (DB_HOST.clone(), *DB_PORT)
        } else {
            start_testcontainer().await
        };

        // Connect to database
        let connect_options = PgConnectOptions::new()
            .host(&host)
            .port(port)
            .username(&DB_USERNAME)
            .password(&DB_PASSWORD)
            .database(&DB_DEFAULT_DATABASE);
        let mut connection = tokio::time::timeout(Duration::from_secs(30), async {
            let mut interval = tokio::time::interval(Duration::from_millis(300));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                interval.tick().await;
                // Per-attempt timeout: under a connection storm at container startup a handshake can
                // stall, which would otherwise consume the whole budget instead of retrying.
                if let Ok(Ok(connection)) =
                    tokio::time::timeout(Duration::from_secs(3), PgConnection::connect_with(&connect_options)).await
                {
                    // Wrap in dropper to ensure connection is closed on dropped and advisory locks are released
                    break AsyncDropper::new(connection.into());
                }
            }
        })
        .await
        .expect("Could not connect to database");

        // Create templates
        setup_templates(&mut connection, &connect_options).await;

        // Find free set of databases
        let index = find_free_set_of_databases(&mut connection).await;

        // Create databases
        let clean = clean.into_iter().collect();
        setup_databases(&mut connection, index, clean).await;

        Self {
            _connection: connection,
            connect_options,
            index,
        }
    }

    /// Returns a lossy url to the database server with the default database
    pub fn connect_url(&self) -> Url {
        self.connect_options.to_url_lossy()
    }

    pub fn audit_log_url(&self) -> Url {
        DbName::WalletProviderAuditLog.url(self.connect_options.clone(), self.index)
    }

    pub fn issuance_server_url(&self) -> Url {
        DbName::IssuanceServer.url(self.connect_options.clone(), self.index)
    }

    pub fn pacf_issuance_server_url(&self) -> Url {
        DbName::PacfIssuanceServer.url(self.connect_options.clone(), self.index)
    }

    pub fn acf_demo_issuer_url(&self) -> Url {
        DbName::AcfDemoIssuer.url(self.connect_options.clone(), self.index)
    }

    pub fn server_utils_url(&self) -> Url {
        // Reuse verification server as it is exactly the same as server utils migrations
        self.verification_server_url()
    }

    pub fn issuer_common_url(&self) -> Url {
        self.issuance_server_url()
    }

    pub fn status_lists_url(&self) -> Url {
        // Reuse issuance server as it contains status lists and only used in the module
        self.issuance_server_url()
    }

    pub fn pid_issuer_url(&self) -> Url {
        DbName::PidIssuer.url(self.connect_options.clone(), self.index)
    }

    pub fn verification_server_url(&self) -> Url {
        DbName::VerificationServer.url(self.connect_options.clone(), self.index)
    }

    pub fn wallet_provider_url(&self) -> Url {
        DbName::WalletProvider.url(self.connect_options.clone(), self.index)
    }
}

fn calc_hash<'a>(args: impl IntoIterator<Item = &'a [u8]>) -> String {
    let mut bytes = Vec::new();
    for arg in args {
        bytes.write_all(arg).unwrap();
        bytes.push(0);
    }
    format!("{:x}", xxh3_128(&bytes))
}

async fn start_testcontainer() -> (String, u16) {
    let cmd_hash = calc_hash(DB_TESTCONTAINER_CMD_ARGS.iter().map(|arg| arg.as_bytes()));

    // Same timeout as testcontainer startup (an image might be needed to pull)
    let container = tokio::time::timeout(Duration::from_secs(60), async {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            let mut request = postgres::Postgres::default()
                .with_user(&DB_USERNAME)
                .with_password(&DB_PASSWORD)
                .with_db_name(&DB_DEFAULT_DATABASE)
                .with_name(&*DB_TESTCONTAINER_IMAGE)
                .with_tag(&*DB_TESTCONTAINER_IMAGE_TAG)
                .with_container_name(&*DB_TESTCONTAINER_NAME)
                .with_cmd(DB_TESTCONTAINER_CMD_ARGS.iter().copied())
                .with_reuse(ReuseDirective::Always)
                // Add labels to force testcontainers to recreate on changes
                .with_label("image", &*DB_TESTCONTAINER_IMAGE)
                .with_label("image-tag", &*DB_TESTCONTAINER_IMAGE_TAG)
                .with_label("cmd-args", &cmd_hash);

            if let Ok(volume_name) = std::env::var("DB_TESTCONTAINER_VOLUME") {
                request = request
                    .with_mount(Mount::volume_mount(volume_name, "/var/lib/postgresql"))
                    // If you use a named volume, ready_conditions need to be overridden
                    // See: https://github.com/testcontainers/testcontainers-rs-modules-community/issues/415
                    .with_ready_conditions(vec![
                        WaitFor::message_on_either_std("listening on IPv4 address"),
                        WaitFor::message_on_either_std("database system is ready to accept connections"),
                    ]);
            }

            let result = request.start().await;
            match result {
                Ok(container) => break container,
                // When the container is not yet started, conflicts are returned, retry after a delay
                Err(TestcontainersError::Client(ClientError::CreateContainer(
                    BollardError::DockerResponseServerError {
                        status_code: 409,
                        message,
                    },
                ))) => {
                    if message.contains("is already in use by container") {
                        _ = remove_testcontainer().await;
                    }
                    continue;
                }
                Err(err) => panic!("Error starting testcontainer: {err}"),
            }
        }
    })
    .await
    .expect("Could not start testcontainer");

    (
        // Testcontainers can have a different port for ipv4 and ipv6
        get_ipv4_addr(container.get_host().await.expect("Could not get testcontainer host")).await,
        container
            .get_host_port_ipv4(*DB_PORT)
            .await
            .expect("Could not get testcontainer port"),
    )
}

async fn remove_testcontainer() -> Result<(), BollardError> {
    let docker = Docker::connect_with_socket_defaults().expect("Could not connect to docker");
    let options = RemoveContainerOptionsBuilder::default().force(true).build();
    docker.remove_container(&DB_TESTCONTAINER_NAME, Some(options)).await
}

async fn get_ipv4_addr(host: url::Host) -> String {
    lookup_host((host.to_string(), 0))
        .await
        .unwrap_or_else(|_| panic!("Could not resolve address for {}", host))
        .filter_map(|addr| match addr {
            SocketAddr::V4(addr) => Some(addr.ip().to_string()),
            SocketAddr::V6(_) => None,
        })
        .next()
        .unwrap_or_else(|| panic!("Could not find an ipv4 address for {}", host))
}

/// Find a free set of databases
///
/// This uses the [1,n] advisory locks from the database server. It randomly
/// starts and tries to acquire a lock. `n` is equal to the available
/// parallelism, which should be equal to the maximum number of worker threads (CPU cores).
async fn find_free_set_of_databases(connection: &mut AsyncDropPgConnection) -> u32 {
    let max_parallel = available_parallelism()
        .expect("Cannot get parallelism")
        .get()
        .try_into()
        .unwrap();
    let max_parallel = match std::env::var("NEXTEST_TEST_THREADS") {
        Ok(text) => {
            let test_threads = text
                .parse::<u32>()
                .unwrap_or_else(|err| panic!("Cannot not parse NEXTEST_TEST_THREADS '{text}': {err}"));
            // Use max parallel if higher than configured test threads, because it can be set lower in a profile
            std::cmp::max(max_parallel, test_threads)
        }
        Err(VarError::NotPresent) => max_parallel,
        Err(err) => panic!("Cannot not read NEXTEST_TEST_THREAD: {err}"),
    };

    tokio::time::timeout(Duration::from_secs(3), async {
        let mut n = rand::rng().random_range(1..=max_parallel);
        let mut interval = tokio::time::interval(Duration::from_millis(100));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            for _ in 1..=max_parallel {
                if connection.try_advisory_lock(n).await {
                    return n;
                }
                if n == max_parallel {
                    n = 0;
                }
                n += 1;
            }
        }
    })
    .await
    .expect("Timed out while waiting for free set of databases")
}

async fn fetch_existing_database<'a, T>(
    connection: &mut AsyncDropPgConnection,
    databases: impl IntoIterator<Item = impl Encode<'a, Postgres> + Type<Postgres> + 'a>,
) -> HashSet<T>
where
    T: FromStr + PartialEq + Eq + Hash,
    T::Err: Debug,
{
    let mut builder = QueryBuilder::new("SELECT datname FROM pg_catalog.pg_database WHERE datname IN");
    let query = builder
        .push_tuples(databases, |mut b, name| {
            b.push_bind(name);
        })
        .build();
    connection
        .as_mut_ref()
        .fetch_all(query)
        .await
        .expect("Could not query for databases")
        .into_iter()
        .map(|row| T::from_str(row.get::<&str, _>(0)))
        .collect::<Result<HashSet<_>, _>>()
        .expect("Could not fetch databases")
}

async fn setup_templates(connection: &mut AsyncDropPgConnection, connect_options: &PgConnectOptions) {
    // Fetch all created databases
    let existing = fetch_existing_database::<DbName>(connection, DbName::VARIANTS.iter().map(DbName::as_ref)).await;

    // Early exit if all databases exists
    if existing.len() == DbName::VARIANTS.len() {
        return;
    }

    // Get exclusive lock to prevent double migration
    connection.advisory_lock(0).await;

    // Update after exclusive lock
    let existing = fetch_existing_database::<DbName>(connection, DbName::VARIANTS.iter().map(DbName::as_ref)).await;

    // Create non-existing databases and migrate
    for name in DbName::VARIANTS {
        if !existing.contains(name) {
            connection
                .as_mut_ref()
                .execute(query(AssertSqlSafe(format!(r#"CREATE DATABASE "{name}""#))))
                .await
                .unwrap_or_else(|e| panic!("Could not create database {}: {}", name, e));

            // Run migrations on all newly created databases. Although we could run migrations on
            // all databases, it does not happen often, and it is easier to just stop and remove the
            // container.
            migrate(*name, connect_options.clone()).await
        }
    }

    // Unlock
    connection.advisory_unlock(0).await;
}

async fn setup_databases(connection: &mut AsyncDropPgConnection, index: u32, clean: HashSet<DbName>) {
    // Fetch all created databases
    let existing =
        fetch_existing_database::<String>(connection, DbName::VARIANTS.iter().map(|name| name.with_index(index))).await;

    // Create tables from template that do not exist
    for name in DbName::VARIANTS {
        let indexed_name = name.with_index(index);

        // Drop with force if clean table is requested
        let exist = match (existing.contains(&indexed_name), clean.contains(name)) {
            (true, true) => {
                connection
                    .as_mut_ref()
                    .execute(query(AssertSqlSafe(format!(
                        r#"DROP DATABASE "{}" WITH (FORCE)"#,
                        indexed_name
                    ))))
                    .await
                    .unwrap_or_else(|e| panic!("Could not drop database {}: {}", indexed_name, e));
                false
            }
            (exist, _) => exist,
        };

        if !exist {
            // Use advisory lock on source database, because it cannot be copied concurrently
            connection.advisory_lock(name.advisory_lock()).await;
            connection
                .as_mut_ref()
                .execute(query(AssertSqlSafe(format!(
                    r#"CREATE DATABASE "{indexed_name}" TEMPLATE "{name}""#
                ))))
                .await
                .unwrap_or_else(|e| panic!("Could not create database {}: {}", indexed_name, e));
            connection.advisory_unlock(name.advisory_lock()).await;
        }
    }
}

async fn migrate(name: DbName, connect_options: PgConnectOptions) {
    let url = name.template_url(connect_options);
    let pool = connection_from_url(url.clone()).await;
    match name {
        DbName::IssuanceServer => issuer_common_migrations::Migrator::up(&pool, None).await,
        DbName::PacfIssuanceServer => issuer_common_migrations::Migrator::up(&pool, None).await,
        DbName::AcfDemoIssuer => acf_demo_issuer_migrations::Migrator::up(&pool, None).await,
        DbName::PidIssuer => pid_issuer_migrations::Migrator::up(&pool, None).await,
        DbName::VerificationServer => server_utils_migrations::Migrator::up(&pool, None).await,
        DbName::WalletProvider => wallet_provider_migrations::Migrator::up(&pool, None).await,
        DbName::WalletProviderAuditLog => audit_log_migrations::Migrator::up(&pool, None).await,
    }
    .unwrap_or_else(|e| panic!("Could not migrate database {}: {}", name, e));
    _ = pool.close().await;
}

pub async fn connection_from_url(url: Url) -> DatabaseConnection {
    Database::connect(default_connection_options(url))
        .await
        .expect("cannot connect to database")
}

pub fn default_connection_options(url: Url) -> sea_orm::ConnectOptions {
    let mut connection_options = sea_orm::ConnectOptions::new(url);
    connection_options
        // Wait gracefully for a connection to become available instead of failing fast when
        // many parallel tests briefly oversubscribe the Postgres server.
        .acquire_timeout(Duration::from_secs(10))
        .connect_timeout(Duration::from_secs(3))
        .max_connections(5)
        .sqlx_logging(true)
        .sqlx_logging_level(LevelFilter::Trace);
    connection_options
}
