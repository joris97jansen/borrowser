//! Storage identities and time supplied by the Browser-selected session.

use crate::{cookies::CookieJar, http_cache::HttpCache};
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
            .retire_cookie_jar();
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
        let Clock::Fixed { current, .. } = &context.0.clock else {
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
        context
            .http_cache()
            .lock()
            .expect("HTTP cache lock")
            .retire();
        context.retire_cookie_jar();
        *context = StorageContext::new(
            context.boundary().profile(),
            context.boundary().mode(),
            match &context.0.clock {
                Clock::System => Clock::System,
                Clock::Fixed { initial, .. } => Clock::fixed(*initial),
            },
        );
    }
}

/// Issuance-bound session namespace and time source. Keys retain only the
/// immutable identity, so advancing time never affects matching.
#[derive(Clone)]
pub struct StorageContext(Arc<Context>);

struct Context {
    boundary: StorageBoundary,
    clock: Clock,
    http_cache: Arc<Mutex<HttpCache>>,
    cookie_jar: Mutex<CookieJar>,
}

impl StorageContext {
    fn new(profile: StorageProfileId, mode: StorageMode, clock: Clock) -> Self {
        Self(Arc::new(Context {
            boundary: StorageBoundary(Arc::new(Boundary { profile, mode })),
            clock,
            http_cache: Arc::default(),
            cookie_jar: Mutex::default(),
        }))
    }

    pub fn boundary(&self) -> &StorageBoundary {
        &self.0.boundary
    }

    /// Wall time for storage policy, including HTTP dates and cookie expiry.
    pub fn now(&self) -> SystemTime {
        match &self.0.clock {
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

    fn retire_cookie_jar(&self) {
        self.cookie_jar()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retire();
    }

    pub(crate) fn clock_kind(&self) -> &'static str {
        match &self.0.clock {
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
}

fn is_http_origin(origin: &Origin) -> bool {
    matches!(origin.scheme(), Some("http" | "https"))
}
