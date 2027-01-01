use std::sync::{Arc, Mutex};

use core_types::ResourceKind;

use super::{
    CacheField, CacheLookup, CacheStorageRejection, CacheTimes, FreshnessState, HttpCache,
    HttpCacheKey, StoredMetadata, StoredResponse, http_date::parse_http_date, singleton,
    valid_etag,
};
use crate::{
    FetchRequest, HeaderError, HttpHeaders, NetEvent, NetworkResponseInfo, StorageContext,
};

pub(crate) struct Revalidation {
    cache: Arc<Mutex<HttpCache>>,
    key: HttpCacheKey,
    selected: Arc<StoredResponse>,
    clock: StorageContext,
}

enum EntryUpdate {
    Refresh(StoredResponse),
    Replace(StoredResponse),
    Discard,
}

#[derive(Debug)]
enum UpdateRejection {
    TargetMismatch,
    ValidatorMismatch,
    Headers(HeaderError),
    Storage(CacheStorageRejection),
}

impl std::fmt::Display for UpdateRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TargetMismatch => f.write_str("target-mismatch"),
            Self::ValidatorMismatch => f.write_str("validator-mismatch"),
            Self::Headers(error) => write!(f, "headers({error:?})"),
            Self::Storage(reason) => write!(f, "storage({reason:?})"),
        }
    }
}

pub(crate) struct Unusable304 {
    reason: UpdateRejection,
    discarded: bool,
}

impl std::fmt::Display for Unusable304 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} discarded={}", self.reason, self.discarded)
    }
}

impl Revalidation {
    pub(crate) fn prepare(
        cache: Arc<Mutex<HttpCache>>,
        request: &FetchRequest,
        kind: ResourceKind,
    ) -> Option<(Self, Option<FetchRequest>)> {
        let clock = request.storage_context()?.clone();
        let key = HttpCacheKey::for_request(request).ok()?;
        let (selected, reason) = {
            let cache = cache.lock().expect("HTTP cache lock");
            let CacheLookup::Hit {
                entry, freshness, ..
            } = cache.lookup(&key, request.headers(), clock.now())
            else {
                return None;
            };
            let FreshnessState::Stale(reason) = freshness.state else {
                return None;
            };
            (Arc::clone(entry.response), reason)
        };
        let entry = super::HttpCacheEntry {
            key: &key,
            response: &selected,
        };
        // The real backend can faithfully serialize ASCII request fields.
        let etag = entry.etag().filter(|value| value.is_ascii());
        let modified = entry.last_modified().map(|(_, raw)| raw);
        let conditional = request.for_revalidation(etag, modified);
        let (if_none_match, if_modified_since) = (etag.is_some(), modified.is_some());
        crate::log::log_revalidation(
            request.request_id(),
            kind,
            format_args!(
                "request stale={reason:?} if_none_match={if_none_match} if_modified_since={if_modified_since} conditional={}",
                matches!(conditional, Ok(Some(_)))
            ),
        );
        if let Err(error) = &conditional {
            crate::log::log_revalidation(request.request_id(), kind, error);
        }
        Some((
            Self {
                cache,
                key,
                selected,
                clock,
            },
            conditional.ok().flatten(),
        ))
    }

    pub(crate) fn clock(&self) -> &StorageContext {
        &self.clock
    }

    pub(crate) fn matches_target(&self, response: &NetworkResponseInfo) -> bool {
        matches!(
            response.response_url(),
            Some(Ok(parsed)) if parsed.url.retrieval_serialization() == self.key.request_url.as_str()
        )
    }

    pub(crate) fn refresh(
        &self,
        request: &FetchRequest,
        conditional: &FetchRequest,
        response: NetworkResponseInfo,
        times: CacheTimes,
    ) -> Result<(NetworkResponseInfo, Arc<[u8]>, bool), Unusable304> {
        if !self.matches_target(&response) {
            return Err(Unusable304 {
                reason: UpdateRejection::TargetMismatch,
                discarded: false,
            });
        }
        let fields = response.headers();
        // An explicitly connection-scoped field cannot validate or update the
        // representation, even if its name is normally end-to-end.
        let connection = fields
            .values("connection")
            .flat_map(|value| value.split(|&b| b == b','));
        if connection.map(<[u8]>::trim_ascii).any(|name| {
            UPDATE_FIELDS
                .iter()
                .any(|field| name.eq_ignore_ascii_case(field.as_bytes()))
        }) || !validators_match(conditional.headers(), fields)
        {
            return Err(Unusable304 {
                reason: UpdateRejection::ValidatorMismatch,
                discarded: false,
            });
        }
        let updated = self.merge(request, response, times);
        match updated {
            Ok((response, metadata)) => {
                let body = Arc::clone(&self.selected.body);
                let stored = self.commit(EntryUpdate::Refresh(StoredResponse {
                    metadata,
                    body: Arc::clone(&body),
                }));
                Ok((response, body, stored))
            }
            Err(reason) => {
                // A compatible 304 can revoke eligibility (e.g. no-store).
                // Never leave the selected stale entry available in that case.
                Err(Unusable304 {
                    reason,
                    discarded: self.commit(EntryUpdate::Discard),
                })
            }
        }
    }

    fn merge(
        &self,
        request: &FetchRequest,
        response: NetworkResponseInfo,
        times: CacheTimes,
    ) -> Result<(NetworkResponseInfo, StoredMetadata), UpdateRejection> {
        let fields = response.headers();
        for (field, rejection) in [
            ("set-cookie", CacheStorageRejection::SetCookie),
            (
                "content-range",
                CacheStorageRejection::PartialRepresentation,
            ),
        ] {
            if fields.values(field).next().is_some() {
                return Err(UpdateRejection::Storage(rejection));
            }
        }
        let mut headers = HttpHeaders::new();
        for (name, value) in self.selected.metadata.headers.iter() {
            if matches!(name, "age" | "date")
                || (UPDATE_FIELDS.contains(&name) && fields.values(name).next().is_some())
            {
                continue;
            }
            headers
                .append(name, value)
                .map_err(UpdateRejection::Headers)?;
        }
        for (name, value) in fields
            .iter()
            .filter(|(name, _)| UPDATE_FIELDS.contains(name))
        {
            headers
                .append(name, value)
                .map_err(UpdateRejection::Headers)?;
        }
        let response =
            response.with_revalidated_representation(self.selected.metadata.status, headers);
        let body_len = self.selected.body.len();
        let metadata = StoredMetadata::new(
            &self.key,
            request.headers(),
            &response,
            body_len,
            body_len,
            times,
        )
        .map_err(UpdateRejection::Storage)?;
        Ok((response, metadata))
    }

    pub(crate) fn replace(
        &self,
        request: &FetchRequest,
        completion: &NetEvent,
        body: Option<&[u8]>,
        times: CacheTimes,
    ) -> (Result<(), CacheStorageRejection>, bool) {
        let replacement = body
            .ok_or(CacheStorageRejection::BodyTooLarge)
            .and_then(|body| {
                StoredResponse::new(&self.key, request.headers(), completion, body, times)
            });
        match replacement {
            Ok(response) => (Ok(()), self.commit(EntryUpdate::Replace(response))),
            Err(reason) => (Err(reason), self.commit(EntryUpdate::Discard)),
        }
    }

    fn commit(&self, update: EntryUpdate) -> bool {
        let mut cache = self.cache.lock().expect("HTTP cache lock");
        let Some(current) = cache.entries.get(&self.key) else {
            return false;
        };
        // Refreshes are based on the exact metadata snapshot. A full
        // replacement or revocation also supersedes a concurrent refresh
        // of the same body, while a separately acquired body keeps its slot.
        let applies = match &update {
            EntryUpdate::Refresh(_) => Arc::ptr_eq(current, &self.selected),
            EntryUpdate::Replace(_) | EntryUpdate::Discard => {
                Arc::ptr_eq(&current.body, &self.selected.body)
            }
        };
        if !applies {
            return false;
        }
        match update {
            EntryUpdate::Refresh(response) | EntryUpdate::Replace(response) => {
                cache.entries.insert(self.key.clone(), Arc::new(response));
            }
            EntryUpdate::Discard => {
                cache.entries.remove(&self.key);
            }
        }
        true
    }
}

const UPDATE_FIELDS: &[&str] = &[
    "age",
    "cache-control",
    "content-location",
    "date",
    "etag",
    "expires",
    "last-modified",
    "vary",
];

fn validators_match(sent: &HttpHeaders, received: &HttpHeaders) -> bool {
    let sent_etag = sent.values("if-none-match").next();
    let received_etag = singleton(received, "etag", valid_etag);
    let modified = singleton(received, "last-modified", parse_http_date);
    if modified == CacheField::Invalid {
        return false;
    }
    match received_etag {
        CacheField::Invalid => false,
        CacheField::Value(()) => {
            let Some(sent) = sent_etag else {
                return false;
            };
            let received = received.values("etag").next().unwrap().trim_ascii();
            match received.strip_prefix(b"W/") {
                Some(opaque) => opaque == sent.strip_prefix(b"W/").unwrap_or(sent),
                None => sent == received,
            }
        }
        CacheField::Absent if sent_etag.is_some() => false,
        CacheField::Absent => {
            // A Last-Modified-only 304 can omit representation metadata.
            let sent = sent
                .values("if-modified-since")
                .next()
                .and_then(parse_http_date);
            match modified {
                CacheField::Value(received) => sent == Some(received),
                CacheField::Absent => sent.is_some(),
                CacheField::Invalid => false,
            }
        }
    }
}
