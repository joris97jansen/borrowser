//! Partitioned storage for completed HTTP representations. Lookup reports
//! presence in the store. Fetch will decide reuse after freshness and variant
//! selection are implemented.

use std::{collections::HashMap, fmt, time::SystemTime};

use addressing::{BrowserUrl, ResourceIdentityKey};

use crate::{
    FetchRequest, HttpHeaders, HttpStatus, NetEvent, RequestMethod, StorageKey,
    headers::split_header_value,
};

#[cfg(test)]
mod tests;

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
        let key_bytes = url_bytes
            + storage_key.origin().serialize().len()
            + storage_key.partition().top_level_origin().serialize().len();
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
    SetCookie,
    PartialRepresentation,
    InvalidResponseUrl,
    ResponseUrlMismatch,
    BodyLengthMismatch,
    BodyTooLarge,
    EntryTooLarge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheStorageDecision {
    Stored,
    Rejected(CacheStorageRejection),
}

#[derive(Debug)]
pub enum CacheLookup<'a> {
    Hit(HttpCacheEntry<'a>),
    Miss,
}

#[derive(Default)]
pub struct HttpCache {
    entries: HashMap<HttpCacheKey, StoredResponse>,
}

impl HttpCache {
    pub fn lookup(&self, key: &HttpCacheKey) -> CacheLookup<'_> {
        match self.entries.get_key_value(key) {
            Some((key, response)) => CacheLookup::Hit(HttpCacheEntry { key, response }),
            None => CacheLookup::Miss,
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
        match StoredResponse::new(&key, request_headers, completion, body, times) {
            Ok(response) => {
                self.entries.insert(key, response);
                CacheStorageDecision::Stored
            }
            Err(reason) => CacheStorageDecision::Rejected(reason),
        }
    }
}

struct StoredResponse {
    status: HttpStatus,
    headers: HttpHeaders,
    body: Box<[u8]>,
    response_url: BrowserUrl,
    times: CacheTimes,
    requires_revalidation: bool,
    size: CacheEntrySize,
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
        let status = response
            .status()
            .filter(|status| status.code() == 200)
            .ok_or_else(|| UnsupportedStatus(response.status()))?;
        if request_headers.values("authorization").next().is_some() {
            return Err(Authorization);
        }
        if cache_directives(request_headers).any(|name| name.eq_ignore_ascii_case(b"no-store")) {
            return Err(RequestNoStore);
        }
        let headers = response.headers();
        let mut private = false;
        let mut requires_revalidation = false;
        for name in cache_directives(headers) {
            if name.eq_ignore_ascii_case(b"no-store") {
                return Err(ResponseNoStore);
            }
            private |= name.eq_ignore_ascii_case(b"private");
            requires_revalidation |= name.eq_ignore_ascii_case(b"no-cache");
        }
        if private {
            return Err(PrivateResponse);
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
        if body.len() != progress.delivered_bytes() {
            return Err(BodyLengthMismatch);
        }
        if body.len() > MAX_CACHE_BODY_BYTES {
            return Err(BodyTooLarge);
        }
        let entry_bytes = (key.key_bytes + headers.byte_count() + body.len())
            .checked_add(response_url.as_str().len())
            .filter(|&bytes| bytes <= MAX_CACHE_ENTRY_BYTES)
            .ok_or(EntryTooLarge)?;
        if response_url.retrieval_serialization() != key.request_url.as_str() {
            return Err(ResponseUrlMismatch);
        }

        Ok(Self {
            status,
            headers: headers.clone(),
            body: body.into(),
            response_url: response_url.clone(),
            times,
            requires_revalidation,
            size: CacheEntrySize {
                body_bytes: body.len(),
                entry_bytes,
            },
        })
    }
}

fn cache_directives(headers: &HttpHeaders) -> impl Iterator<Item = &[u8]> {
    headers
        .values("cache-control")
        .flat_map(split_header_value)
        .filter_map(|member| member.split(|&byte| byte == b'=').next())
        .map(<[u8]>::trim_ascii_end)
}

/// An entry borrows its complete key and stored representation from the cache.
pub struct HttpCacheEntry<'a> {
    key: &'a HttpCacheKey,
    response: &'a StoredResponse,
}

impl HttpCacheEntry<'_> {
    pub fn key(&self) -> &HttpCacheKey {
        self.key
    }

    pub fn status(&self) -> HttpStatus {
        self.response.status
    }

    /// Original admitted fields. Wire length and coding describe the acquired
    /// response, while the stored body contains delivered bytes.
    pub fn headers(&self) -> &HttpHeaders {
        &self.response.headers
    }

    pub fn body(&self) -> &[u8] {
        &self.response.body
    }

    pub fn response_url(&self) -> &BrowserUrl {
        &self.response.response_url
    }

    pub fn times(&self) -> CacheTimes {
        self.response.times
    }

    pub fn size(&self) -> CacheEntrySize {
        self.response.size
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

    /// Records response `no-cache`. Raw freshness fields remain in the headers
    /// for the later age and freshness policy.
    pub fn requires_revalidation(&self) -> bool {
        self.response.requires_revalidation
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
