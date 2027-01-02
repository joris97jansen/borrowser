//! Network loading subsystem.
//!
//! This crate owns browser resource fetching for HTML, CSS, images, and local
//! files. It exposes a small streaming event API while keeping HTTP client
//! policy, TLS configuration, byte-limit enforcement, and transport details
//! behind focused internal modules.

mod agent;
mod backend;
mod body;
mod content_disposition;
mod content_length;
mod content_type;
mod cookies;
mod date;
mod event;
pub mod fake;
mod fetch;
mod file;
mod headers;
pub mod http_cache;
mod limits;
mod log;
mod policy;
mod redirect;
mod request;
mod response;
mod storage;
mod stream;
mod tls;

pub use body::BodyProgress;
pub use content_disposition::ResponseContentDisposition;
pub use content_length::DeclaredContentLength;
pub use content_type::{ContentType, InvalidContentType, ResponseContentType};
pub use event::{NetEvent, NetworkErrorKind, ResourceLimitKind};
pub use fetch::{fetch_stream, fetch_stream_revalidating};
pub use headers::{HeaderError, HttpHeaders};
pub use policy::{HttpClientPolicy, HttpTimeoutPolicy, TlsTrustStore};
pub use redirect::{RedirectError, RedirectHop};
pub use request::{
    CacheMode, CredentialsMode, FetchRequest, RedirectPolicy, RequestAdmissionError, RequestMethod,
};
pub use response::{HttpStatus, HttpStatusClass, NetworkResponseInfo, ResponseAdmissionError};
pub use storage::{
    ClockAdvanceError, NetworkPartitionKey, NetworkStorageClear, NetworkStorageSelection,
    NetworkStorageSnapshot, NetworkStoreDebug, StorageBoundary, StorageContext, StorageKey,
    StorageMode, StorageProfileId, StorageQuota, StorageRequestContext, StorageSession,
    StorageUsage,
};

#[cfg(test)]
mod tests;
