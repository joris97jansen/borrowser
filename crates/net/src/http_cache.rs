//! Partitioned storage, variant selection and freshness for completed HTTP
//! representations. Fetch owns the decision to reuse or revalidate a match.

use std::{collections::VecDeque, fmt, sync::Arc, time::SystemTime};

use addressing::{BrowserUrl, ResourceIdentityKey};

use crate::{
    FetchRequest, HttpHeaders, HttpStatus, NetEvent, NetworkResponseInfo, NetworkStoreDebug,
    RequestMethod, StorageKey, StorageQuota, StorageUsage, headers::is_token_byte,
};

pub(crate) mod fetch_policy;
mod http_date;
mod metadata;
mod revalidation;
#[cfg(test)]
mod tests;

use http_date::parse_http_date;
pub use metadata::{
    CacheControl, CacheField, CacheFreshness, FreshnessLifetime, FreshnessMetadata, FreshnessState,
    StaleReason,
};
use metadata::{singleton, valid_etag};

pub(crate) const CACHE_PROFILE_QUOTA: StorageQuota = StorageQuota {
    max_entries: 16,
    max_bytes: 8 * 1024 * 1024,
};
pub(crate) const CACHE_KEY_QUOTA: StorageQuota = StorageQuota {
    max_entries: 8,
    max_bytes: 4 * 1024 * 1024,
};

pub const MAX_CACHE_BODY_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_CACHE_ENTRY_BYTES: usize = MAX_CACHE_BODY_BYTES + 32 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheKeyError {
    UnsupportedMethod,
    UnsupportedUrl,
    MissingStorageKey,
    StorageOriginMismatch,
    KeyTooLarge,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HttpCacheKey {
    storage_key: StorageKey,
    method: RequestMethod,
    request_url: ResourceIdentityKey,
    key_bytes: usize,
}

impl HttpCacheKey {
    /// Build a key for the effective HTTP target. Method tokens are case-sensitive.
    pub fn new(
        storage_key: StorageKey,
        request_url: &BrowserUrl,
        method: &str,
    ) -> Result<Self, CacheKeyError> {
        if method != "GET" {
            return Err(CacheKeyError::UnsupportedMethod);
        }
        if !matches!(request_url.scheme(), "http" | "https")
            || !request_url.username().is_empty()
            || request_url.password().is_some()
        {
            return Err(CacheKeyError::UnsupportedUrl);
        }
        let url_bytes = request_url.retrieval_serialization().len();
        if url_bytes > MAX_CACHE_ENTRY_BYTES {
            return Err(CacheKeyError::KeyTooLarge);
        }
        if storage_key.origin() != &request_url.url_origin() {
            return Err(CacheKeyError::StorageOriginMismatch);
        }
        let key_bytes = url_bytes + storage_key.origin_bytes();
        if key_bytes > MAX_CACHE_ENTRY_BYTES {
            return Err(CacheKeyError::KeyTooLarge);
        }
        Ok(Self {
            storage_key,
            method: RequestMethod::Get,
            request_url: request_url.retrieval_key(),
            key_bytes,
        })
    }

    /// Derive the key from Fetch's issuance-bound context and effective target.
    pub fn for_request(request: &FetchRequest) -> Result<Self, CacheKeyError> {
        let storage_key = request
            .storage_key()
            .ok_or(CacheKeyError::MissingStorageKey)?;
        let method = match request.method() {
            RequestMethod::Get => "GET",
        };
        Self::new(storage_key, request.current_url(), method)
    }

    pub fn storage_key(&self) -> &StorageKey {
        &self.storage_key
    }

    pub fn method(&self) -> RequestMethod {
        self.method
    }

    pub fn request_url(&self) -> &ResourceIdentityKey {
        &self.request_url
    }
}

/// Wall-clock observations supplied by Fetch, from the captured storage clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheTimes {
    pub stored_at: SystemTime,
    pub response_time: Option<SystemTime>,
    pub request_time: Option<SystemTime>,
}

/// Logical bytes retained for the body and the full representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheEntrySize {
    pub body_bytes: usize,
    pub entry_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheStorageRejection {
    IncompleteResponse,
    UnsupportedStatus(Option<HttpStatus>),
    Authorization,
    RequestNoStore,
    ResponseNoStore,
    PrivateResponse,
    MalformedCacheControl,
    VaryStar,
    UnsupportedVaryField,
    MalformedVary,
    SetCookie,
    PartialRepresentation,
    InvalidResponseUrl,
    ResponseUrlMismatch,
    BodyLengthMismatch,
    BodyTooLarge,
    EntryTooLarge,
    Retired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheStorageDecision {
    Stored,
    Rejected(CacheStorageRejection),
}

#[derive(Debug)]
pub enum CacheLookup<'a> {
    Hit {
        entry: HttpCacheEntry<'a>,
        freshness: CacheFreshness,
        vary_fields_matched: usize,
    },
    Miss(CacheMissReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheMissReason {
    NoEntry,
    VaryMismatch { field: &'static str },
}

#[derive(Default)]
pub struct HttpCache {
    // Admission order, oldest first. The quota caps scans at 16 entries.
    entries: VecDeque<(HttpCacheKey, Arc<StoredResponse>)>,
    quota_evictions: u64,
    cleared_entries: u64,
    retired: bool,
}

impl HttpCache {
    pub(crate) fn retire(&mut self) {
        self.entries = VecDeque::new();
        self.retired = true;
    }

    pub(crate) fn clear(&mut self, key: Option<&StorageKey>) -> (Self, StorageUsage) {
        let mut entries = std::mem::take(&mut self.entries);
        let mut cleared = StorageUsage::default();
        entries.retain(|(entry, response)| {
            if key.is_none_or(|key| entry.storage_key() == key) {
                cleared.add_entry(response.metadata.quota_bytes);
                false
            } else {
                true
            }
        });
        self.retired = true;
        let next = Self {
            entries,
            quota_evictions: self.quota_evictions,
            cleared_entries: self.cleared_entries.saturating_add(cleared.entries as u64),
            retired: false,
        };
        (next, cleared)
    }

    pub(crate) fn storage_debug(&self, key: Option<&StorageKey>) -> NetworkStoreDebug {
        NetworkStoreDebug {
            usage: self.usage(key),
            quota_evictions: self.quota_evictions,
            cleared_entries: self.cleared_entries,
        }
    }

    fn usage(&self, key: Option<&StorageKey>) -> StorageUsage {
        let mut usage = StorageUsage::default();
        for (entry, response) in &self.entries {
            if key.is_none_or(|key| entry.storage_key() == key) {
                usage.add_entry(response.metadata.quota_bytes);
            }
        }
        usage
    }

    fn stored(&self, key: &HttpCacheKey) -> Option<&(HttpCacheKey, Arc<StoredResponse>)> {
        self.entries.iter().find(|(entry, _)| entry == key)
    }

    fn remove(&mut self, key: &HttpCacheKey) {
        if let Some(index) = self.entries.iter().position(|(entry, _)| entry == key) {
            self.entries.remove(index);
        }
    }

    fn install(&mut self, key: HttpCacheKey, response: StoredResponse) {
        self.remove(&key);
        let mut key_usage = self.usage(Some(key.storage_key()));
        key_usage.add_entry(response.metadata.quota_bytes);
        while CACHE_KEY_QUOTA.exceeded_by(key_usage) {
            let index = self
                .entries
                .iter()
                .position(|(entry, _)| entry.storage_key() == key.storage_key())
                .expect("an admitted response fits in an empty storage key");
            let evicted = self.evict(index);
            key_usage.remove_entry(evicted);
        }
        let mut session_usage = self.usage(None);
        session_usage.add_entry(response.metadata.quota_bytes);
        while CACHE_PROFILE_QUOTA.exceeded_by(session_usage) {
            let evicted = self.evict(0);
            session_usage.remove_entry(evicted);
        }
        self.entries.push_back((key, Arc::new(response)));
    }

    fn evict(&mut self, index: usize) -> usize {
        let (_, evicted) = self
            .entries
            .remove(index)
            .expect("an admitted response fits in an empty cache");
        self.quota_evictions = self.quota_evictions.saturating_add(1);
        evicted.metadata.quota_bytes
    }

    pub fn lookup(
        &self,
        key: &HttpCacheKey,
        request_headers: &HttpHeaders,
        now: SystemTime,
    ) -> CacheLookup<'_> {
        let Some((key, response)) = self.stored(key) else {
            return CacheLookup::Miss(CacheMissReason::NoEntry);
        };
        if let Some(field) = response
            .metadata
            .vary
            .iter()
            .find(|field| !field.matches(request_headers))
        {
            return CacheLookup::Miss(CacheMissReason::VaryMismatch { field: field.name });
        }
        CacheLookup::Hit {
            entry: HttpCacheEntry { key, response },
            freshness: response
                .metadata
                .freshness
                .evaluate(response.metadata.times, now),
            vary_fields_matched: response.metadata.vary.len(),
        }
    }

    /// Submit the effective request fields and the collected body from the same
    /// Fetch operation as its terminal event. Rejection leaves the store intact.
    pub fn store(
        &mut self,
        key: HttpCacheKey,
        request_headers: &HttpHeaders,
        completion: &NetEvent,
        body: &[u8],
        times: CacheTimes,
    ) -> CacheStorageDecision {
        if self.retired {
            return CacheStorageDecision::Rejected(CacheStorageRejection::Retired);
        }
        match StoredResponse::new(&key, request_headers, completion, body, times) {
            Ok(response) => {
                self.install(key, response);
                CacheStorageDecision::Stored
            }
            Err(reason) => CacheStorageDecision::Rejected(reason),
        }
    }
}

struct StoredResponse {
    metadata: StoredMetadata,
    body: Arc<[u8]>,
}

struct StoredMetadata {
    status: HttpStatus,
    headers: HttpHeaders,
    response_url: BrowserUrl,
    times: CacheTimes,
    freshness: FreshnessMetadata,
    has_etag: bool,
    last_modified: Option<SystemTime>,
    vary: Vec<VaryField>,
    size: CacheEntrySize,
    quota_bytes: usize,
}

impl StoredResponse {
    fn new(
        key: &HttpCacheKey,
        request_headers: &HttpHeaders,
        completion: &NetEvent,
        body: &[u8],
        times: CacheTimes,
    ) -> Result<Self, CacheStorageRejection> {
        use CacheStorageRejection::*;

        let NetEvent::Done {
            response,
            body: progress,
            ..
        } = completion
        else {
            return Err(IncompleteResponse);
        };
        let metadata = StoredMetadata::new(
            key,
            request_headers,
            response,
            body.len(),
            progress.delivered_bytes(),
            times,
        )?;
        Ok(Self {
            metadata,
            body: body.into(),
        })
    }
}

impl StoredMetadata {
    fn new(
        key: &HttpCacheKey,
        request_headers: &HttpHeaders,
        response: &NetworkResponseInfo,
        body_len: usize,
        delivered_bytes: usize,
        times: CacheTimes,
    ) -> Result<Self, CacheStorageRejection> {
        use CacheStorageRejection::*;

        let status = response
            .status()
            .filter(|status| status.code() == 200)
            .ok_or_else(|| UnsupportedStatus(response.status()))?;
        if request_headers.values("authorization").next().is_some() {
            return Err(Authorization);
        }
        let (request_control, malformed_request_control) = CacheControl::parse(request_headers);
        if request_control.no_store {
            return Err(RequestNoStore);
        }
        let headers = response.headers();
        let (control, malformed_control) = CacheControl::parse(headers);
        if control.no_store {
            return Err(ResponseNoStore);
        }
        if control.private {
            return Err(PrivateResponse);
        }
        if malformed_request_control || malformed_control {
            return Err(MalformedCacheControl);
        }
        if headers.values("set-cookie").next().is_some() {
            return Err(SetCookie);
        }
        if request_headers.values("range").next().is_some()
            || headers.values("content-range").next().is_some()
        {
            return Err(PartialRepresentation);
        }
        let response_url = match response.response_url() {
            Some(Ok(parsed)) => &parsed.url,
            _ => return Err(InvalidResponseUrl),
        };
        if body_len != delivered_bytes {
            return Err(BodyLengthMismatch);
        }
        if body_len > MAX_CACHE_BODY_BYTES {
            return Err(BodyTooLarge);
        }
        let vary_names = vary_names(headers)?;
        let mut vary_bytes = 0;
        // Approximate heap and fixed metadata costs in addition to logical bytes.
        let mut overhead_bytes = 256 + 48 * headers.iter().len() + 32 * vary_names.len();
        for &name in &vary_names {
            for value in request_headers.values(name) {
                vary_bytes += name.len() + value.trim_ascii().len() + 4;
                overhead_bytes += 24;
            }
        }
        let entry_bytes = (key.key_bytes + headers.byte_count() + body_len + vary_bytes)
            .checked_add(response_url.as_str().len())
            .filter(|&bytes| bytes <= MAX_CACHE_ENTRY_BYTES)
            .ok_or(EntryTooLarge)?;
        let quota_bytes = entry_bytes + overhead_bytes;
        if quota_bytes > CACHE_KEY_QUOTA.max_bytes {
            return Err(EntryTooLarge);
        }
        if response_url.retrieval_serialization() != key.request_url.as_str() {
            return Err(ResponseUrlMismatch);
        }
        let vary = vary_names
            .into_iter()
            .map(|name| VaryField {
                name,
                values: request_headers
                    .values(name)
                    .map(|value| value.trim_ascii().into())
                    .collect(),
            })
            .collect();

        Ok(Self {
            status,
            headers: headers.clone(),
            response_url: response_url.clone(),
            times,
            freshness: FreshnessMetadata::parse(headers, control),
            has_etag: singleton(headers, "etag", valid_etag) == CacheField::Value(()),
            last_modified: match singleton(headers, "last-modified", parse_http_date) {
                CacheField::Value(time) => Some(time),
                _ => None,
            },
            vary,
            size: CacheEntrySize {
                body_bytes: body_len,
                entry_bytes,
            },
            quota_bytes,
        })
    }
}

fn vary_names(headers: &HttpHeaders) -> Result<Vec<&'static str>, CacheStorageRejection> {
    use CacheStorageRejection::*;

    let mut names = Vec::new();
    for member in headers
        .values("vary")
        .flat_map(|value| value.split(|&byte| byte == b','))
        .map(<[u8]>::trim_ascii)
        .filter(|member| !member.is_empty())
    {
        let name = if member.eq_ignore_ascii_case(b"accept") {
            "accept"
        } else if member.eq_ignore_ascii_case(b"accept-language") {
            "accept-language"
        } else if member == b"*" {
            return Err(VaryStar);
        } else if member.iter().copied().all(is_token_byte) {
            return Err(UnsupportedVaryField);
        } else {
            return Err(MalformedVary);
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    Ok(names)
}

struct VaryField {
    name: &'static str,
    values: Vec<Box<[u8]>>,
}

impl VaryField {
    fn matches(&self, headers: &HttpHeaders) -> bool {
        self.values
            .iter()
            .map(AsRef::as_ref)
            .eq(headers.values(self.name).map(<[u8]>::trim_ascii))
    }
}

/// An entry borrows its complete key and stored representation from the cache.
pub struct HttpCacheEntry<'a> {
    key: &'a HttpCacheKey,
    response: &'a Arc<StoredResponse>,
}

impl HttpCacheEntry<'_> {
    pub fn key(&self) -> &HttpCacheKey {
        self.key
    }

    pub fn status(&self) -> HttpStatus {
        self.response.metadata.status
    }

    /// Stored representation fields, including any successful cache update.
    /// Length and coding describe the acquired body before decoding.
    pub fn headers(&self) -> &HttpHeaders {
        &self.response.metadata.headers
    }

    pub fn body(&self) -> &[u8] {
        &self.response.body
    }

    pub fn response_url(&self) -> &BrowserUrl {
        &self.response.metadata.response_url
    }

    pub fn times(&self) -> CacheTimes {
        self.response.metadata.times
    }

    pub fn size(&self) -> CacheEntrySize {
        self.response.metadata.size
    }

    /// Raw validator and Vary field occurrences retain their admitted order.
    pub fn etag_fields(&self) -> impl Iterator<Item = &[u8]> {
        self.headers().values("etag")
    }

    pub fn last_modified_fields(&self) -> impl Iterator<Item = &[u8]> {
        self.headers().values("last-modified")
    }

    pub fn vary_fields(&self) -> impl Iterator<Item = &[u8]> {
        self.headers().values("vary")
    }

    pub fn freshness_metadata(&self) -> FreshnessMetadata {
        self.response.metadata.freshness
    }

    /// Validated entity tag, including the weak prefix when present.
    pub fn etag(&self) -> Option<&[u8]> {
        self.response
            .metadata
            .has_etag
            .then(|| self.etag_fields().next().map(<[u8]>::trim_ascii))
            .flatten()
    }

    /// Parsed modification time and its original validator value (without OWS).
    pub fn last_modified(&self) -> Option<(SystemTime, &[u8])> {
        Some((
            self.response.metadata.last_modified?,
            self.last_modified_fields().next()?.trim_ascii(),
        ))
    }

    /// Records response `no-cache`. See lookup freshness for other stale cases.
    pub fn requires_revalidation(&self) -> bool {
        self.response.metadata.freshness.cache_control.no_cache
    }
}

impl fmt::Debug for HttpCacheEntry<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpCacheEntry")
            .field("status", &self.status())
            .field("size", &self.size())
            .field("requires_revalidation", &self.requires_revalidation())
            .finish_non_exhaustive()
    }
}
