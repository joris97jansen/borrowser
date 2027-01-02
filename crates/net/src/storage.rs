//! Storage identities and time supplied by the Browser-selected session.

use crate::{
    cookies::{COOKIE_DOMAIN_LIMIT, COOKIE_KEY_QUOTA, COOKIE_PROFILE_QUOTA, CookieJar},
    http_cache::{CACHE_KEY_QUOTA, CACHE_PROFILE_QUOTA, HttpCache},
};
use addressing::Origin;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct StorageProfileId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StorageMode {
    /// State is eligible for future persistence and currently held in memory.
    Persistent,
    /// State belongs to a private lifetime without profile writeback.
    Ephemeral,
}

/// Shared runtime session. Cloning shares its current boundary across tabs.
#[derive(Clone)]
pub struct StorageSession(Arc<Session>);

struct Session {
    current: Mutex<StorageContext>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.current
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .retire();
    }
}

impl StorageSession {
    pub fn new(profile: StorageProfileId, mode: StorageMode) -> Self {
        Self::with_clock(profile, mode, Clock::System)
    }

    pub fn with_fixed_clock(
        profile: StorageProfileId,
        mode: StorageMode,
        initial: SystemTime,
    ) -> Self {
        Self::with_clock(profile, mode, Clock::fixed(initial))
    }

    fn with_clock(profile: StorageProfileId, mode: StorageMode, clock: Clock) -> Self {
        Self(Arc::new(Session {
            current: Mutex::new(StorageContext::new(profile, mode, clock)),
        }))
    }

    /// Capture the current namespace for one issued operation.
    pub fn capture(&self) -> StorageContext {
        self.0.current.lock().expect("storage session lock").clone()
    }

    pub fn advance_clock(&self, by: Duration) -> Result<SystemTime, ClockAdvanceError> {
        let context = self.0.current.lock().expect("storage session lock");
        let Clock::Fixed { current, .. } = context.0.clock.as_ref() else {
            return Err(ClockAdvanceError::SystemClock);
        };
        let mut current = current.lock().expect("storage clock lock");
        let next = current.checked_add(by).ok_or(ClockAdvanceError::Overflow)?;
        *current = next;
        Ok(next)
    }

    /// Retire the current namespace. Issued requests retain their old identity
    /// and clock. A fixed clock in the new namespace starts at its initial time.
    pub fn reset(&self) {
        let mut context = self.0.current.lock().expect("storage session lock");
        context.retire();
        *context = StorageContext::new(
            context.boundary().profile(),
            context.boundary().mode(),
            match context.0.clock.as_ref() {
                Clock::System => Clock::System,
                Clock::Fixed { initial, .. } => Clock::fixed(*initial),
            },
        );
    }

    /// Clear the selected stores in this session. A key from another session
    /// has no effect. Operations issued before a clear keep their old handles.
    pub fn clear_network_storage(
        &self,
        selection: NetworkStorageSelection,
        key: Option<&StorageKey>,
    ) -> NetworkStorageClear {
        let mut current = self.0.current.lock().expect("storage session lock");
        let mut cleared = NetworkStorageClear::default();
        if key.is_some_and(|key| key.partition().boundary() != current.boundary()) {
            return cleared;
        }
        let context = Arc::make_mut(&mut current.0);
        if matches!(
            selection,
            NetworkStorageSelection::All | NetworkStorageSelection::Cache
        ) {
            let (next, removed) = context
                .http_cache
                .lock()
                .expect("HTTP cache lock")
                .clear(key);
            cleared.cache = removed;
            context.http_cache = Arc::new(Mutex::new(next));
        }
        if matches!(
            selection,
            NetworkStorageSelection::All | NetworkStorageSelection::Cookies
        ) {
            let (next, removed) = context
                .cookie_jar
                .lock()
                .expect("cookie jar lock")
                .clear(key);
            cleared.cookies = removed;
            context.cookie_jar = Arc::new(Mutex::new(next));
        }
        cleared
    }

    /// Redacted diagnostics. An optional key filters live usage, while
    /// eviction and clearing counters describe the current session namespace.
    pub fn network_storage_debug_snapshot(
        &self,
        key: Option<&StorageKey>,
    ) -> NetworkStorageSnapshot {
        let current = self.0.current.lock().expect("storage session lock");
        let cache = current.http_cache().lock().expect("HTTP cache lock");
        let cookies = current.cookie_jar().lock().expect("cookie jar lock");
        NetworkStorageSnapshot {
            boundary: current.boundary().clone(),
            scoped_usage: key.is_some(),
            cache: cache.storage_debug(key),
            cookies: cookies.storage_debug(key),
            expired_cookies: cookies.expired_evictions(),
            cache_profile_quota: CACHE_PROFILE_QUOTA,
            cache_storage_key_quota: CACHE_KEY_QUOTA,
            cookie_profile_quota: COOKIE_PROFILE_QUOTA,
            cookie_storage_key_quota: COOKIE_KEY_QUOTA,
            cookie_domain_limit: COOKIE_DOMAIN_LIMIT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkStorageSelection {
    All,
    Cache,
    Cookies,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StorageUsage {
    pub entries: usize,
    pub bytes: usize,
}

impl StorageUsage {
    pub(crate) fn add_entry(&mut self, bytes: usize) {
        self.entries += 1;
        self.bytes += bytes;
    }

    pub(crate) fn remove_entry(&mut self, bytes: usize) {
        self.entries -= 1;
        self.bytes -= bytes;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StorageQuota {
    pub max_entries: usize,
    pub max_bytes: usize,
}

impl StorageQuota {
    pub(crate) fn exceeded_by(self, usage: StorageUsage) -> bool {
        usage.entries > self.max_entries || usage.bytes > self.max_bytes
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetworkStorageClear {
    pub cache: StorageUsage,
    pub cookies: StorageUsage,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetworkStoreDebug {
    pub usage: StorageUsage,
    pub quota_evictions: u64,
    pub cleared_entries: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkStorageSnapshot {
    pub boundary: StorageBoundary,
    pub scoped_usage: bool,
    pub cache: NetworkStoreDebug,
    pub cookies: NetworkStoreDebug,
    pub expired_cookies: u64,
    pub cache_profile_quota: StorageQuota,
    pub cache_storage_key_quota: StorageQuota,
    pub cookie_profile_quota: StorageQuota,
    pub cookie_storage_key_quota: StorageQuota,
    pub cookie_domain_limit: usize,
}

/// Issuance-bound session namespace and time source. Keys retain only the
/// immutable identity, so advancing time never affects matching.
#[derive(Clone)]
pub struct StorageContext(Arc<Context>);

#[derive(Clone)]
struct Context {
    boundary: StorageBoundary,
    clock: Arc<Clock>,
    http_cache: Arc<Mutex<HttpCache>>,
    cookie_jar: Arc<Mutex<CookieJar>>,
}

impl StorageContext {
    fn new(profile: StorageProfileId, mode: StorageMode, clock: Clock) -> Self {
        Self(Arc::new(Context {
            boundary: StorageBoundary(Arc::new(Boundary { profile, mode })),
            clock: Arc::new(clock),
            http_cache: Arc::default(),
            cookie_jar: Arc::default(),
        }))
    }

    pub fn boundary(&self) -> &StorageBoundary {
        &self.0.boundary
    }

    /// Wall time for storage policy, including HTTP dates and cookie expiry.
    pub fn now(&self) -> SystemTime {
        match self.0.clock.as_ref() {
            Clock::System => SystemTime::now(),
            Clock::Fixed { current, .. } => *current.lock().expect("storage clock lock"),
        }
    }

    pub(crate) fn http_cache(&self) -> &Arc<Mutex<HttpCache>> {
        &self.0.http_cache
    }

    pub(crate) fn cookie_jar(&self) -> &Mutex<CookieJar> {
        &self.0.cookie_jar
    }

    fn retire(&self) {
        self.http_cache()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retire();
        self.cookie_jar()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retire();
    }

    pub(crate) fn clock_kind(&self) -> &'static str {
        match self.0.clock.as_ref() {
            Clock::System => "system",
            Clock::Fixed { .. } => "fixed",
        }
    }
}

/// In-memory session namespace captured at issuance. Its identity survives
/// cloning, and reset produces a fresh one even for the same profile and mode.
#[derive(Clone)]
pub struct StorageBoundary(Arc<Boundary>);

struct Boundary {
    profile: StorageProfileId,
    mode: StorageMode,
}

impl StorageBoundary {
    pub fn profile(&self) -> StorageProfileId {
        self.0.profile
    }

    pub fn mode(&self) -> StorageMode {
        self.0.mode
    }
}

impl PartialEq for StorageBoundary {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for StorageBoundary {}

impl Hash for StorageBoundary {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).hash(state);
    }
}

impl fmt::Debug for StorageBoundary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StorageBoundary")
            .field("profile", &self.profile())
            .field("session", &"<opaque>")
            .field("mode", &self.mode())
            .finish()
    }
}

enum Clock {
    System,
    Fixed {
        initial: SystemTime,
        current: Mutex<SystemTime>,
    },
}

impl Clock {
    fn fixed(initial: SystemTime) -> Self {
        Self::Fixed {
            initial,
            current: Mutex::new(initial),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockAdvanceError {
    SystemClock,
    Overflow,
}

impl fmt::Display for ClockAdvanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::SystemClock => "system storage clock cannot be advanced",
            Self::Overflow => "storage clock advancement would overflow",
        })
    }
}

impl std::error::Error for ClockAdvanceError {}

/// Known top-level context in the static Browser runtime.
#[derive(Clone, Copy, Debug)]
pub enum StorageRequestContext {
    /// The effective target supplies the top-level origin for each attempt.
    TopLevelNavigation,
    /// Reload or history traversal. Uses the same key as a fresh navigation,
    /// but the original navigation's site context is unavailable.
    TopLevelHistoryNavigation,
    /// The admitted requesting origin is that of the committed top-level document.
    TopLevelDocument,
}

/// Network state is scoped to the session and the exact top-level HTTP(S)
/// origin. The origin is a conservative stand-in pending schemeful site support.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NetworkPartitionKey {
    boundary: StorageBoundary,
    top_level_origin: Origin,
}

impl NetworkPartitionKey {
    pub fn new(boundary: StorageBoundary, top_level_origin: Origin) -> Option<Self> {
        is_http_origin(&top_level_origin).then_some(Self {
            boundary,
            top_level_origin,
        })
    }

    pub fn boundary(&self) -> &StorageBoundary {
        &self.boundary
    }

    pub fn top_level_origin(&self) -> &Origin {
        &self.top_level_origin
    }
}

/// Origin-scoped state within a network partition. Paths, query, fragments
/// and credentials do not participate in this identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StorageKey {
    partition: NetworkPartitionKey,
    origin: Origin,
}

impl StorageKey {
    pub fn new(partition: NetworkPartitionKey, origin: Origin) -> Option<Self> {
        is_http_origin(&origin).then_some(Self { partition, origin })
    }

    pub fn partition(&self) -> &NetworkPartitionKey {
        &self.partition
    }

    pub fn origin(&self) -> &Origin {
        &self.origin
    }

    pub(crate) fn origin_bytes(&self) -> usize {
        self.origin.serialize().len() + self.partition.top_level_origin().serialize().len()
    }
}

fn is_http_origin(origin: &Origin) -> bool {
    matches!(origin.scheme(), Some("http" | "https"))
}
