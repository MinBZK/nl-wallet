use std::time::Duration;

use chrono::DateTime;
use chrono::Utc;
use crypto::utils::random_string;
use dashmap::DashMap;
use dashmap::mapref::entry::Entry;
use derive_more::AsRef;
use derive_more::Display;
use derive_more::From;
use derive_more::Into;
use oauth::token::AuthorizationCode;
use serde::Deserialize;
use serde::Serialize;
use utils::generator::Generator;
use utils::generator::TimeGenerator;
pub trait SessionDataType {
    const TYPE: &'static str;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Active,
    Finished { has_succeeded: bool },
}

pub trait HasProgress {
    fn progress(&self) -> Progress;
}

pub trait Expirable {
    fn is_expired(&self) -> bool;
    fn expire(&mut self);
}

#[derive(Debug, Clone)]
pub struct SessionState<T> {
    pub data: T,
    pub token: SessionToken,
    pub last_active: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum SessionStoreError {
    #[error("token {0} already exists")]
    DuplicateToken(SessionToken),
    #[error("error while serializing: {0}")]
    Serialize(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),
    #[error("error while deserializing: {0}")]
    Deserialize(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),
    #[error("something went wrong: {0}")]
    Other(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),
}

#[trait_variant::make(Send)]
pub trait SessionStore<T>
where
    T: HasProgress + Expirable,
{
    async fn get(&self, token: &SessionToken) -> Result<Option<SessionState<T>>, SessionStoreError>;
    async fn write(&self, session: SessionState<T>, is_new: bool) -> Result<(), SessionStoreError>;
    async fn cleanup(&self) -> Result<(), SessionStoreError>;
}

/// Different timeout values that should be used by the [`SessionStore::cleanup()`] implementation.
#[derive(Debug, Clone, Copy)]
pub struct SessionStoreTimeouts {
    /// After this amount of inactivity, an active session should be expired. [`SessionStore::get()`] applies this
    /// too, so a session expires on time even when [`SessionStore::cleanup()`] has not run yet.
    pub expiration: Duration,
    /// After this amount of time, a successfully completed session should be removed.
    pub successful_deletion: Duration,
    /// After this amount of time, a failed or expired session should be removed.
    pub failed_deletion: Duration,
}

#[derive(Debug)]
pub struct MemorySessionStore<T, G = TimeGenerator> {
    pub timeouts: SessionStoreTimeouts,
    time: G,
    // Store the session state and expired boolean as the value
    sessions: DashMap<SessionToken, SessionState<T>>,
}

impl<T> SessionState<T> {
    pub fn new(token: SessionToken, data: T) -> SessionState<T> {
        SessionState {
            data,
            token,
            last_active: Utc::now(),
        }
    }
}

impl<T> SessionState<T>
where
    T: HasProgress + Expirable,
{
    pub fn is_timed_out(&self, expiry_cutoff: DateTime<Utc>) -> bool {
        !self.data.is_expired() && matches!(self.data.progress(), Progress::Active) && self.last_active < expiry_cutoff
    }
}

impl Default for SessionStoreTimeouts {
    fn default() -> Self {
        Self {
            expiration: Duration::from_secs(30 * 60),
            successful_deletion: Duration::from_secs(5 * 60),
            failed_deletion: Duration::from_secs(4 * 60 * 60),
        }
    }
}

impl<T, G> MemorySessionStore<T, G> {
    pub fn new_with_time(timeouts: SessionStoreTimeouts, time: G) -> Self {
        MemorySessionStore {
            timeouts,
            time,
            sessions: DashMap::new(),
        }
    }
}

impl<T> MemorySessionStore<T> {
    pub fn new(timeouts: SessionStoreTimeouts) -> Self {
        Self::new_with_time(timeouts, TimeGenerator)
    }
}

impl<T> Default for MemorySessionStore<T, TimeGenerator> {
    fn default() -> Self {
        Self::new(Default::default())
    }
}

impl<T, G> SessionStore<T> for MemorySessionStore<T, G>
where
    T: HasProgress + Expirable + Clone + Send + Sync,
    G: Generator<DateTime<Utc>> + Send + Sync,
{
    async fn get(&self, token: &SessionToken) -> Result<Option<SessionState<T>>, SessionStoreError> {
        let expiry_cutoff = self.time.generate() - self.timeouts.expiration;

        let session = self.sessions.get(token).map(|session| {
            let mut session = session.clone();
            // Cleanup only runs periodically, so a session can time out before cleanup marks it as expired.
            if session.is_timed_out(expiry_cutoff) {
                session.data.expire();
            }
            session
        });

        Ok(session)
    }

    async fn write(&self, session: SessionState<T>, is_new: bool) -> Result<(), SessionStoreError> {
        // Get an `Entry` from the `HashMap`, so that we obtain a lock for that `SessionToken`.
        // This prevents a race condition between checking if the session is present and inserting it,
        // since we do not have a mutable reference on the `DashMap`.
        let entry = self.sessions.entry(session.token.clone());

        if matches!(entry, Entry::Occupied(_)) && is_new {
            return Err(SessionStoreError::DuplicateToken(session.token));
        }

        entry.insert(session);

        Ok(())
    }

    async fn cleanup(&self) -> Result<(), SessionStoreError> {
        let now = self.time.generate();
        let succeeded_cutoff = now - self.timeouts.successful_deletion;
        let failed_cutoff = now - self.timeouts.failed_deletion;
        let expiry_cutoff = now - self.timeouts.expiration;

        self.sessions.retain(|_, session| {
            match (session.data.progress(), session.data.is_expired()) {
                // Remove all succeeded sessions that are older than the "successful_deletion" timeout.
                (Progress::Finished { has_succeeded }, false) if has_succeeded => {
                    session.last_active >= succeeded_cutoff
                }
                // Remove all failed and expired sessions that are older than the "failed_deletion" timeout.
                (Progress::Finished { .. }, false) | (_, true) => session.last_active >= failed_cutoff,
                _ => true,
            }
        });

        // For all active sessions that are older than the "expiration" timeout,
        // update the last active time and set them to expired.
        self.sessions.iter_mut().for_each(|mut session| {
            if session.is_timed_out(expiry_cutoff) {
                session.last_active = now;
                session.data.expire();
            }
        });

        Ok(())
    }
}

/// Identifies a session in a URL, as passed from the issuer/RP to the holder using the `url` field of
/// [`ServiceEngagement`](super::iso::ServiceEngagement)) or [`ReaderEngagement`](super::iso::ReaderEngagement).
///
/// In issuance, this token is the part of the `ServiceEngagement` that identifies the session. During the session, the
/// issuer additionally chooses a `SessionId` that must after that be present in each protocol message. The
/// `SessionToken` is distinct from `SessionId` because the `ServiceEngagement` that contains the `SessionToken` may be
/// transmitted over an insecure channel (e.g. a QR code). By not using the `SessionId` for this, the issuer transmits
/// this to the holder in response to its first HTTPS request, so that it remains secret between them. Since in later
/// protocol messages the issuer enforces that the correct session ID is present, this means that only the party that
/// sends the first HTTP request can send later HTTP requests for the session.
#[derive(Debug, Clone, PartialEq, Eq, Hash, AsRef, From, Into, Display, Serialize, Deserialize)]
#[cfg_attr(test, from(String, &'static str))]
pub struct SessionToken(String);

impl SessionToken {
    pub fn new_random() -> Self {
        random_string(32).into()
    }
}

impl From<SessionToken> for AuthorizationCode {
    fn from(value: SessionToken) -> Self {
        AuthorizationCode::from(value.0)
    }
}

impl From<AuthorizationCode> for SessionToken {
    fn from(value: AuthorizationCode) -> Self {
        SessionToken::from(value.as_ref().to_string())
    }
}

#[cfg(any(test, feature = "test"))]
pub mod test {
    use std::assert_matches;
    use std::fmt::Debug;
    use std::sync::Arc;

    use parking_lot::RwLock;
    use tokio::time;
    use utils::generator::mock::MockTimeGenerator;

    use super::*;

    // Helper trait that signifies that a type has a constructor that generates random data.
    pub trait RandomData {
        fn new_random() -> Self;
    }

    /// Test reading and writing to a `SessionStore` implementation.
    pub async fn test_session_store_get_write<T>(session_store: &impl SessionStore<T>)
    where
        T: Debug + Clone + HasProgress + Expirable + RandomData + Eq,
    {
        // Generate a new random token and session state.
        let token = SessionToken::new_random();
        let session = SessionState::new(token.clone(), T::new_random());

        // The token should not be present in the store.
        assert!(session_store.get(&token).await.expect("should succeed").is_none());

        // Writing the session state to the store and retrieving it should succeed.
        session_store
            .write(session.clone(), true)
            .await
            .expect("should succeed");

        let session_read = session_store
            .get(&token)
            .await
            .expect("should succeed")
            .expect("should return session");

        assert_eq!(session_read.data, session.data);
        assert_eq!(session_read.token, token);
        // The maximum precision for PostgreSQL is 1 microsecond.
        assert_eq!(
            session_read.last_active.timestamp_micros(),
            session.last_active.timestamp_micros()
        );

        // Generate new session state for the same token.
        let updated_session = SessionState {
            data: T::new_random(),
            token: token.clone(),
            last_active: session.last_active + Duration::from_secs(1),
        };

        // Writing this as new data should return an error that indicates data for this token already exists.
        assert_matches!(
            session_store.write(updated_session.clone(), true).await.expect_err("should return error"),
            SessionStoreError::DuplicateToken(duplicate_token) if duplicate_token == token
        );

        // Writing this data as an update should succeed.
        session_store
            .write(updated_session.clone(), false)
            .await
            .expect("should succeed");

        let session_read = session_store
            .get(&token)
            .await
            .expect("should succeed")
            .expect("should return session");

        assert_ne!(session_read.data, session.data);
        assert_eq!(session_read.data, updated_session.data);
        assert_eq!(session_read.token, token);
        // The maximum precision for PostgreSQL is 1 microsecond.
        assert_ne!(
            session_read.last_active.timestamp_micros(),
            session.last_active.timestamp_micros()
        );
        assert_eq!(
            session_read.last_active.timestamp_micros(),
            updated_session.last_active.timestamp_micros()
        );
    }

    pub async fn test_session_store_cleanup<T>(
        session_store: &impl SessionStore<T>,
        mock_time: &RwLock<DateTime<Utc>>,
        token: SessionToken,
        session_progress: Progress,
        max_time: Duration,
    ) -> Result<Option<SessionState<T>>, SessionStoreError>
    where
        T: HasProgress + Expirable + From<Progress>,
    {
        // Get the mock time.
        let t1 = *mock_time.read();

        // Create new active session state and update it to the requested progress, so that the cleanup is tested on
        // updated session state. This should be present in the store after cleanup, as the time has not advanced.
        let session = SessionState {
            data: T::from(Progress::Active),
            token: token.clone(),
            last_active: t1,
        };

        session_store.write(session, true).await.unwrap();

        let session = SessionState {
            data: T::from(session_progress),
            token: token.clone(),
            last_active: t1,
        };

        session_store.write(session, false).await.unwrap();
        session_store.cleanup().await.unwrap();

        let _ = session_store.get(&token).await.expect("should succeed");

        // Advance the time right up to the requested threshold, the session state should still be retrievable.
        let t2 = t1 + max_time;
        *mock_time.write() = t2;

        session_store.cleanup().await.unwrap();

        let _ = session_store.get(&token).await.expect("should succeed");

        // Advance the time to just after the requested threshold and return the result of retrieving the session state.
        let t3 = t2 + chrono::Duration::milliseconds(1);
        *mock_time.write() = t3;

        session_store.cleanup().await.unwrap();

        session_store.get(&token).await
    }

    pub async fn test_session_store_cleanup_expiration<T>(
        session_store: &impl SessionStore<T>,
        timeouts: &SessionStoreTimeouts,
        mock_time: &RwLock<DateTime<Utc>>,
    ) where
        T: HasProgress + Expirable + From<Progress>,
    {
        // Retrieving active session state after the "expiration" timeout should result in an expired error.
        let token = SessionToken::new_random();
        let session = test_session_store_cleanup(
            session_store,
            mock_time,
            token.clone(),
            Progress::Active,
            timeouts.expiration,
        )
        .await
        .expect("should succeed")
        .expect("should return session");

        assert!(session.data.is_expired());

        // Advance the time right up to the "failed_deletion" timeout, the session state should still be expired.
        let t4 = *mock_time.read() + timeouts.failed_deletion;
        *mock_time.write() = t4;

        session_store.cleanup().await.unwrap();

        let session = session_store
            .get(&token)
            .await
            .expect("should succeed")
            .expect("should return session");

        assert!(session.data.is_expired());

        // Advance the time just after the "failed_deletion" timeout and the session should no longer be present.
        let t5 = t4 + chrono::Duration::milliseconds(1);
        *mock_time.write() = t5;

        session_store.cleanup().await.unwrap();

        let session = session_store.get(&token).await.expect("should succeed");

        assert!(session.is_none());
    }

    pub async fn test_session_store_cleanup_successful_deletion<T>(
        session_store: &impl SessionStore<T>,
        timeouts: &SessionStoreTimeouts,
        mock_time: &RwLock<DateTime<Utc>>,
    ) where
        T: HasProgress + Expirable + From<Progress>,
    {
        // Retrieving succeeded session state after the "successful_deletion"
        // timeout should result in the state no longer being present.
        let token = SessionToken::new_random();
        let session = test_session_store_cleanup(
            session_store,
            mock_time,
            token.clone(),
            Progress::Finished { has_succeeded: true },
            timeouts.successful_deletion,
        )
        .await
        .expect("should succeed");

        assert!(session.is_none());
    }

    pub async fn test_session_store_cleanup_failed_deletion<T>(
        session_store: &impl SessionStore<T>,
        timeouts: &SessionStoreTimeouts,
        mock_time: &RwLock<DateTime<Utc>>,
    ) where
        T: Expirable + HasProgress + From<Progress>,
    {
        // Retrieving failed session state after the "failed_deletion"
        // timeout should result in the state no longer being present.
        let token = SessionToken::new_random();
        let session = test_session_store_cleanup(
            session_store,
            mock_time,
            token.clone(),
            Progress::Finished { has_succeeded: false },
            timeouts.failed_deletion,
        )
        .await
        .expect("should succeed");

        assert!(session.is_none());
    }

    pub async fn test_session_store_get_expiration<T>(
        session_store: &impl SessionStore<T>,
        timeouts: &SessionStoreTimeouts,
        mock_time: &RwLock<DateTime<Utc>>,
    ) where
        T: HasProgress + Expirable + From<Progress>,
    {
        let t1 = *mock_time.read();
        let token = SessionToken::new_random();
        let session = SessionState {
            data: T::from(Progress::Active),
            token: token.clone(),
            last_active: t1,
        };

        session_store.write(session, true).await.unwrap();

        // Without running cleanup, the session should be active just before the "expiration" timeout...
        let t2 = t1 + timeouts.expiration;
        *mock_time.write() = t2 - chrono::Duration::milliseconds(1);

        let session = session_store.get(&token).await.unwrap().expect("should return session");
        assert!(!session.data.is_expired());

        // ...and expired just after it.
        *mock_time.write() = t2 + chrono::Duration::milliseconds(1);

        let session = session_store.get(&token).await.unwrap().expect("should return session");
        assert!(session.data.is_expired());
    }

    pub async fn test_memory_store_with_cleanup_task<T, G>(
        session_store: Arc<MemorySessionStore<T, G>>,
        token: SessionToken,
        mock_time: &RwLock<DateTime<Utc>>,
        interval: Duration,
    ) where
        T: HasProgress + Expirable + Clone + Send + Sync,
        G: Generator<DateTime<Utc>> + Send + Sync + 'static,
    {
        assert!(!session_store.get(&token).await.unwrap().unwrap().data.is_expired());

        // Advance the clock just enough so that session expiry will have occurred.
        let expiry_time = Utc::now() + session_store.timeouts.expiration;
        *mock_time.write() = expiry_time;

        time::pause();
        time::advance(interval + Duration::from_millis(1)).await;
        time::resume();
        time::sleep(Duration::from_millis(100)).await;

        assert!(session_store.get(&token).await.unwrap().unwrap().data.is_expired());

        // Advance the clock again so that the expired session will be purged.
        *mock_time.write() = expiry_time + session_store.timeouts.failed_deletion + Duration::from_millis(1);

        time::pause();
        time::advance(interval + Duration::from_millis(1)).await;
        time::resume();
        time::sleep(Duration::from_millis(100)).await;

        assert!(session_store.get(&token).await.unwrap().is_none());
    }

    pub fn memory_session_store_with_mock_time<T>()
    -> (MemorySessionStore<T, MockTimeGenerator>, Arc<RwLock<DateTime<Utc>>>) {
        let time_generator = MockTimeGenerator::default();
        let mock_time = Arc::clone(&time_generator.time);
        let session_store = MemorySessionStore::new_with_time(Default::default(), time_generator);

        (session_store, mock_time)
    }
}

#[cfg(test)]
mod tests {
    use self::test::RandomData;
    use self::test::memory_session_store_with_mock_time;
    use super::*;

    /// A mock data type that adheres to all the trait bounds necessary for testing.
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct MockSessionData {
        progress: Progress,
        is_expired: bool,
        data: Vec<u8>,
    }

    impl MockSessionData {
        fn new(progress: Progress) -> Self {
            Self {
                progress,
                is_expired: false,
                data: crypto::utils::random_bytes(32),
            }
        }
    }

    impl From<Progress> for MockSessionData {
        fn from(value: Progress) -> Self {
            Self::new(value)
        }
    }

    impl HasProgress for MockSessionData {
        fn progress(&self) -> Progress {
            self.progress
        }
    }

    impl Expirable for MockSessionData {
        fn is_expired(&self) -> bool {
            self.is_expired
        }

        fn expire(&mut self) {
            self.is_expired = true;
        }
    }

    impl RandomData for MockSessionData {
        fn new_random() -> Self {
            Self::new(Progress::Active)
        }
    }

    #[tokio::test]
    async fn test_memory_session_store_get_write() {
        let session_store = MemorySessionStore::<MockSessionData, _>::default();
        test::test_session_store_get_write(&session_store).await;
    }

    #[tokio::test]
    async fn test_memory_session_store_cleanup_expiration() {
        let (session_store, mock_time) = memory_session_store_with_mock_time::<MockSessionData>();

        test::test_session_store_cleanup_expiration(&session_store, &session_store.timeouts, mock_time.as_ref()).await;
    }

    #[tokio::test]
    async fn test_memory_session_store_get_expiration() {
        let (session_store, mock_time) = memory_session_store_with_mock_time::<MockSessionData>();

        test::test_session_store_get_expiration(&session_store, &session_store.timeouts, mock_time.as_ref()).await;
    }

    #[tokio::test]
    async fn test_memory_session_store_cleanup_successful_deletion() {
        let (session_store, mock_time) = memory_session_store_with_mock_time::<MockSessionData>();

        test::test_session_store_cleanup_successful_deletion(
            &session_store,
            &session_store.timeouts,
            mock_time.as_ref(),
        )
        .await;
    }

    #[tokio::test]
    async fn test_memory_session_store_cleanup_failed_deletion() {
        let (session_store, mock_time) = memory_session_store_with_mock_time::<MockSessionData>();

        test::test_session_store_cleanup_failed_deletion(&session_store, &session_store.timeouts, mock_time.as_ref())
            .await;
    }
}
