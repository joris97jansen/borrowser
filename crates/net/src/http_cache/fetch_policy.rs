//! Fetch's per-attempt decision to reuse a cache entry or acquire a response.

use std::{
    io::Cursor,
    sync::{Arc, Mutex},
};

use core_types::ResourceKind;

use super::{
    CacheLookup, CacheStorageDecision, CacheStorageRejection, CacheTimes, FreshnessState,
    HttpCache, HttpCacheKey, StaleReason,
    revalidation::{Revalidation, Unusable304},
};
use crate::{
    CacheMode, FetchRequest, HttpHeaders, NetEvent, NetworkResponseInfo, StorageContext,
    backend::AcquiredHttpResponse,
    log::{log_cache_decision, log_revalidation},
};

pub(crate) enum CachePlan {
    Replay(AcquiredHttpResponse),
    Network(Option<Box<CacheExchange>>),
}

/// A network exchange that can write to the captured cache. The selected
/// candidate and its validators belong to this attempt only.
pub(crate) struct CacheExchange {
    clock: StorageContext,
    target: StoreTarget,
    pub(crate) conditional: Option<FetchRequest>,
}

enum StoreTarget {
    Key {
        cache: Arc<Mutex<HttpCache>>,
        key: HttpCacheKey,
        vacant_only: bool,
    },
    Selected(Revalidation),
}

impl CachePlan {
    pub(crate) fn prepare(
        request: &FetchRequest,
        kind: ResourceKind,
        issued_url: &str,
        legacy: Option<&Arc<Mutex<HttpCache>>>,
        redirected: bool,
    ) -> Self {
        let mode = request.cache_mode();
        if mode == CacheMode::NoStore {
            log_cache_decision(request, kind, "bypass=no-store");
            return Self::Network(None);
        }
        let Some(clock) = request.storage_context() else {
            log_cache_decision(request, kind, "bypass=missing-context");
            return Self::Network(None);
        };
        let key = match HttpCacheKey::for_request(request) {
            Ok(key) => key,
            Err(reason) => {
                log_cache_decision(request, kind, format_args!("bypass={reason:?}"));
                return Self::Network(None);
            }
        };
        let cache = legacy.unwrap_or_else(|| clock.http_cache());
        if legacy.is_some() && (redirected || mode == CacheMode::Reload) {
            return Self::Network(None);
        }

        if mode != CacheMode::Reload {
            let now = clock.now();
            let matched = {
                let cache = cache.lock().expect("HTTP cache lock");
                match cache.lookup(&key, request.headers(), now) {
                    CacheLookup::Hit {
                        entry, freshness, ..
                    } => Ok((Arc::clone(entry.response), freshness)),
                    CacheLookup::Miss(reason) => Err(reason),
                }
            };
            if let Ok((selected, freshness)) = matched {
                let state = freshness.state;
                let control = selected.metadata.freshness.cache_control;
                let force = mode == CacheMode::ForceCache
                    && !control.must_revalidate
                    && matches!(
                        state,
                        FreshnessState::Stale(
                            StaleReason::Expired | StaleReason::NoExplicitLifetime
                        )
                    );
                let reusable =
                    mode != CacheMode::NoCache && (state == FreshnessState::Fresh || force);
                if legacy.is_some() && reusable {
                    return Self::Network(None);
                }
                if reusable
                    && let Some(headers) =
                        replay_headers(&selected.metadata.headers, freshness.current_age.as_secs())
                {
                    let metadata = NetworkResponseInfo::http(
                        request.address(),
                        issued_url.to_owned(),
                        Some(request.current_url().as_str().to_owned()),
                        selected.metadata.status,
                        headers,
                    )
                    .expect("admitted HTTP cache representation")
                    .with_local_cache();
                    log_cache_decision(
                        request,
                        kind,
                        format_args!("lookup=hit decision=replay freshness={state:?}"),
                    );
                    return Self::Replay(AcquiredHttpResponse {
                        metadata,
                        reader: Box::new(Cursor::new(Arc::clone(&selected.body))),
                    });
                }
                // A synthesized Age that exceeds the admitted field budget
                // also sends the request to validation or full acquisition.
                log_cache_decision(
                    request,
                    kind,
                    format_args!("lookup=hit decision=validate freshness={state:?}"),
                );
                let revalidation = Revalidation::new(Arc::clone(cache), key, selected);
                let conditional = revalidation.conditional(request, kind, state);
                return Self::Network(Some(Box::new(CacheExchange {
                    clock: clock.clone(),
                    target: StoreTarget::Selected(revalidation),
                    conditional,
                })));
            } else if let Err(reason) = matched {
                log_cache_decision(request, kind, format_args!("lookup=miss reason={reason:?}"));
            }
        } else {
            log_cache_decision(request, kind, "lookup=bypass reason=reload");
        }

        Self::Network(legacy.is_none().then(|| {
            Box::new(CacheExchange {
                clock: clock.clone(),
                target: StoreTarget::Key {
                    cache: Arc::clone(cache),
                    key,
                    vacant_only: false,
                },
                conditional: None,
            })
        }))
    }
}

impl CacheExchange {
    pub(crate) fn is_revalidating(&self) -> bool {
        matches!(self.target, StoreTarget::Selected(_))
    }

    pub(crate) fn clock(&self) -> &StorageContext {
        &self.clock
    }

    pub(crate) fn refresh(
        &self,
        request: &FetchRequest,
        kind: ResourceKind,
        conditional: &FetchRequest,
        response: NetworkResponseInfo,
        times: CacheTimes,
    ) -> Result<AcquiredHttpResponse, Unusable304> {
        let StoreTarget::Selected(active) = &self.target else {
            unreachable!("only a selected cache entry adds validators")
        };
        let (metadata, body, stored) = active.refresh(request, conditional, response, times)?;
        log_revalidation(
            request.request_id(),
            kind,
            format_args!("update=refreshed stored={stored}"),
        );
        Ok(AcquiredHttpResponse {
            metadata,
            reader: Box::new(Cursor::new(body)),
        })
    }

    pub(crate) fn for_unconditional_retry(
        mut self: Box<Self>,
        reason: &Unusable304,
        populate: bool,
    ) -> Box<Self> {
        if populate && reason.discarded() {
            let StoreTarget::Selected(active) = self.target else {
                unreachable!("only a selected cache entry can be discarded")
            };
            let (cache, key) = active.into_target();
            self.target = StoreTarget::Key {
                cache,
                key,
                vacant_only: true,
            };
        }
        self
    }

    pub(crate) fn complete(
        self,
        request: &FetchRequest,
        kind: ResourceKind,
        done: &NetEvent,
        body: Option<&[u8]>,
        mut times: CacheTimes,
    ) {
        times.stored_at = self.clock.now();
        match self.target {
            StoreTarget::Key {
                cache,
                key,
                vacant_only,
            } => {
                let result = match body {
                    Some(body) => {
                        let mut cache = cache.lock().expect("HTTP cache lock");
                        // A retry can fill a slot it vacated, while holding the
                        // same lock that checks capacity and installs the body.
                        (!vacant_only || !cache.entries.contains_key(&key))
                            .then(|| cache.store(key, request.headers(), done, body, times))
                    }
                    None => Some(CacheStorageDecision::Rejected(
                        CacheStorageRejection::BodyTooLarge,
                    )),
                };
                match result {
                    Some(result) => {
                        log_cache_decision(request, kind, format_args!("store={result:?}"))
                    }
                    None => log_cache_decision(request, kind, "store=skipped reason=slot-changed"),
                }
            }
            StoreTarget::Selected(active) => {
                if let NetEvent::Done { response, .. } = done
                    && active.matches_target(response)
                {
                    let (result, updated) = active.replace(request, done, body, times);
                    log_revalidation(
                        request.request_id(),
                        kind,
                        format_args!("update=replacement result={result:?} changed={updated}"),
                    );
                }
            }
        }
    }
}

fn replay_headers(stored: &HttpHeaders, age_seconds: u64) -> Option<HttpHeaders> {
    let mut headers = HttpHeaders::new();
    for (name, value) in stored.iter().filter(|(name, _)| *name != "age") {
        headers.append(name, value).ok()?;
    }
    headers
        .append("age", age_seconds.to_string().as_bytes())
        .ok()?;
    Some(headers)
}
