use std::{
    collections::VecDeque,
    io::Write,
    sync::{Arc, Mutex, atomic::AtomicBool, mpsc},
    time::{Duration, UNIX_EPOCH},
};

use addressing::{BrowserUrl, ResourceAddress, ResourceKind as Purpose};
use core_types::ResourceKind;

use super::support::{HttpReply, TestHttpServer};
use crate::{
    BodyProgress, FetchRequest, HttpHeaders, HttpStatus, NetEvent, NetworkErrorKind,
    NetworkResponseInfo, RequestMethod, StorageMode, StorageProfileId, StorageRequestContext,
    StorageSession,
    backend::{AcquiredHttpResponse, HttpAcquireError, HttpResponseBackend},
    fake::{FakeNetwork, FakeNetworkBuilder, FakeResponse},
    fetch::fetch_http,
    fetch_stream, fetch_stream_revalidating,
    http_cache::{
        CacheLookup, CacheMissReason, CacheStorageDecision, CacheTimes, FreshnessState, HttpCache,
        HttpCacheKey, MAX_CACHE_BODY_BYTES, StaleReason,
    },
};

const URL: &str = "https://fixture.invalid/data?q=cache#issued";
const ETAG: &str = "\"private-validator\"";
const LAST_MODIFIED: &str = "Thu, 01 Jan 1970 00:00:00 GMT";
const STALE: (&str, &str) = ("cache-control", "max-age=0, stale-if-error=3600");
const OLD: &[u8] = b"old representation";
const NEW: &[u8] = b"new representation";

type SharedCache = Arc<Mutex<HttpCache>>;
type Callback = Arc<dyn Fn(NetEvent) + Send + Sync>;
type Step = Box<dyn FnOnce(&FetchRequest) -> FakeNetwork + Send>;

struct Script(Mutex<VecDeque<Step>>);

impl HttpResponseBackend for Script {
    fn acquire(
        &self,
        request: &FetchRequest,
        kind: ResourceKind,
    ) -> Result<AcquiredHttpResponse, HttpAcquireError> {
        let step = self
            .0
            .lock()
            .unwrap()
            .pop_front()
            .expect("expected acquisition");
        step(request).acquire(request, kind)
    }
}

fn url(input: &str) -> BrowserUrl {
    BrowserUrl::parse(input).unwrap().url
}

fn fields(values: &[(&str, &str)]) -> HttpHeaders {
    let mut headers = HttpHeaders::new();
    for (name, value) in values {
        headers.append(name, value.as_bytes()).unwrap();
    }
    headers
}

fn session() -> StorageSession {
    StorageSession::with_fixed_clock(StorageProfileId(1), StorageMode::Ephemeral, UNIX_EPOCH)
}

fn request(session: &StorageSession, target: &str, top_level: &str) -> FetchRequest {
    let initiator = url(top_level);
    FetchRequest::try_new(
        45,
        ResourceAddress::new(url(target), Purpose::Document),
        RequestMethod::Get,
        fields(&[("accept", "text/html"), ("accept-language", "en")]),
        Some(initiator.clone()),
        Some(initiator.url_origin()),
    )
    .unwrap()
    .with_storage_context(session.capture(), StorageRequestContext::TopLevelDocument)
}

fn seed(cache: &SharedCache, request: &FetchRequest, headers: HttpHeaders, bytes: &[u8]) {
    let now = request.storage_context().unwrap().now();
    let done = NetEvent::Done {
        request_id: request.request_id(),
        response: NetworkResponseInfo::http(
            request.address(),
            request.legacy_issued_url(ResourceKind::Html).unwrap(),
            Some(request.transport_target().as_str().into()),
            HttpStatus::try_from(200).unwrap(),
            headers,
        )
        .unwrap(),
        body: BodyProgress::try_new(ResourceKind::Html, bytes.len()).unwrap(),
    };
    assert_eq!(
        cache.lock().unwrap().store(
            HttpCacheKey::for_request(request).unwrap(),
            request.headers(),
            &done,
            bytes,
            CacheTimes {
                stored_at: now,
                response_time: None,
                request_time: None
            },
        ),
        CacheStorageDecision::Stored,
    );
}

fn reply(
    request: &FetchRequest,
    status: u16,
    headers: &[(&str, &str)],
    bytes: &[u8],
) -> FakeNetwork {
    let mut builder = FakeNetworkBuilder::new();
    builder
        .register_response(
            request.current_url(),
            request.method(),
            FakeResponse::new(
                HttpStatus::try_from(status).unwrap(),
                fields(headers),
                bytes.to_vec(),
                Some(request.transport_target().as_str().into()),
            ),
        )
        .unwrap();
    builder.build()
}

fn collect(start: impl FnOnce(Arc<AtomicBool>, Callback)) -> Vec<NetEvent> {
    let (send, receive) = mpsc::channel();
    start(
        Arc::new(AtomicBool::new(false)),
        Arc::new(move |event| send.send(event).unwrap()),
    );
    let mut events = Vec::new();
    loop {
        match receive.recv_timeout(Duration::from_secs(5)) {
            Ok(event) => events.push(event),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => panic!("Fetch worker did not finish"),
        }
    }
    assert!(matches!(
        events.last(),
        Some(NetEvent::Done { .. } | NetEvent::Error { .. })
    ));
    events
}

fn run(
    cache: &SharedCache,
    request: &FetchRequest,
    steps: impl Into<VecDeque<Step>>,
) -> Vec<NetEvent> {
    collect(|cancel, callback| {
        fetch_http(
            request.clone(),
            ResourceKind::Html,
            Script(Mutex::new(steps.into())),
            cancel,
            callback,
            Some(Arc::clone(cache)),
        )
        .unwrap();
    })
}

fn success(events: &[NetEvent], expected: &[u8]) -> NetworkResponseInfo {
    let [
        NetEvent::Start {
            request_id: start_id,
            response: start,
        },
        chunks @ ..,
        NetEvent::Done {
            request_id,
            response,
            body,
        },
    ] = events
    else {
        panic!("one Start and one Done expected, got {events:?}");
    };
    assert_eq!(start_id, request_id);
    assert_eq!(start, response);
    assert_eq!(body.delivered_bytes(), expected.len());
    let bytes: Vec<_> = chunks
        .iter()
        .flat_map(|event| match event {
            NetEvent::Chunk {
                request_id: id,
                url,
                chunk,
            } => {
                assert_eq!(id, request_id);
                assert_eq!(url, response.requested_url());
                chunk.iter().copied()
            }
            other => panic!("unexpected event {other:?}"),
        })
        .collect();
    assert_eq!(bytes, expected);
    response.clone()
}

fn validators(request: &FetchRequest, etag: Option<&str>, modified: Option<&str>) {
    assert_eq!(
        request
            .headers()
            .values("if-none-match")
            .collect::<Vec<_>>(),
        etag.map(str::as_bytes).as_slice()
    );
    assert_eq!(
        request
            .headers()
            .values("if-modified-since")
            .collect::<Vec<_>>(),
        modified.map(str::as_bytes).as_slice()
    );
}

#[test]
fn at5_validators_merge_once_and_keep_no_cache_stale() {
    for (etag, modified) in [
        (Some(ETAG), None),
        (None, Some(LAST_MODIFIED)),
        (Some(ETAG), Some(LAST_MODIFIED)),
    ] {
        let session = session();
        let request = request(&session, URL, "https://top.invalid/");
        let cache = SharedCache::default();
        let mut headers = fields(&[
            ("cache-control", "max-age=60, no-cache"),
            ("age", "7"),
            ("date", LAST_MODIFIED),
        ]);
        if let Some(etag) = etag {
            headers.append("etag", etag.as_bytes()).unwrap();
        }
        if let Some(modified) = modified {
            headers
                .append("last-modified", modified.as_bytes())
                .unwrap();
        }
        seed(&cache, &request, headers, OLD);
        session.advance_clock(Duration::from_secs(10)).unwrap();
        let original = request.clone();
        let advance = session.clone();
        let events = run(
            &cache,
            &request,
            [Box::new(move |attempt: &FetchRequest| {
                validators(attempt, etag, modified);
                assert_eq!(attempt.address().url(), original.address().url());
                assert_eq!(attempt.current_url(), original.current_url());
                assert_eq!(attempt.method(), original.method());
                assert_eq!(attempt.request_id(), original.request_id());
                assert_eq!(attempt.initiator_url(), original.initiator_url());
                assert_eq!(attempt.requesting_origin(), original.requesting_origin());
                assert_eq!(attempt.redirect_policy(), original.redirect_policy());
                assert_eq!(attempt.storage_key(), original.storage_key());
                assert_eq!(
                    attempt.headers().values("accept").next(),
                    Some(b"text/html".as_slice())
                );
                assert_eq!(
                    attempt.headers().values("accept-language").next(),
                    Some(b"en".as_slice())
                );
                advance.advance_clock(Duration::from_secs(2)).unwrap();
                let updates: Vec<_> = etag
                    .map(|_| ("etag", "W/\"private-validator\""))
                    .into_iter()
                    .collect();
                reply(attempt, 304, &updates, b"304 has no delivered body")
            }) as Step],
        );
        let result = success(&events, OLD);
        assert!(result.was_revalidated());
        assert_eq!(result.status_code(), Some(200));
        assert_eq!(result.requested_url(), URL);
        assert!(result.headers().values("date").next().is_none());
        assert!(result.headers().values("age").next().is_none());
        let cache = cache.lock().unwrap();
        let key = HttpCacheKey::for_request(&request).unwrap();
        let now = session.capture().now();
        let CacheLookup::Hit {
            entry, freshness, ..
        } = cache.lookup(&key, request.headers(), now)
        else {
            panic!("retained entry expected");
        };
        assert_eq!(
            entry.times().request_time,
            Some(UNIX_EPOCH + Duration::from_secs(10))
        );
        assert_eq!(entry.times().response_time, Some(now));
        assert_eq!(entry.times().stored_at, now);
        assert_eq!(freshness.current_age, Duration::from_secs(2));
        assert_eq!(freshness.state, FreshnessState::Stale(StaleReason::NoCache));
        assert_eq!(
            entry.etag(),
            etag.map(|_| b"W/\"private-validator\"".as_slice())
        );
        assert_eq!(
            entry.last_modified().map(|(_, raw)| raw),
            modified.map(str::as_bytes)
        );
    }
}

#[test]
fn at5_real_fetch_merges_304_and_replays_decoded_body() {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(OLD).unwrap();
    let encoded = encoder.finish().unwrap();
    let wire_len = encoded.len() as u64;
    let server = TestHttpServer::spawn(move |request| {
        assert_eq!(request.path, "/data?q=cache");
        if let Some(tag) = request.header("if-none-match") {
            assert_eq!(tag, ETAG);
            assert_eq!(request.header("if-modified-since"), Some(LAST_MODIFIED));
            assert_eq!(request.header("accept"), Some("text/html"));
            HttpReply::response(
                "304 Not Modified",
                vec![
                    ("ETag", ETAG.into()),
                    ("Cache-Control", "public".into()),
                    ("Cache-Control", "max-age=90".into()),
                    ("Age", "3".into()),
                    ("Vary", "Accept-Language".into()),
                    ("Content-Type", "application/json".into()),
                    ("Content-Encoding", "br".into()),
                    ("X-304-Only", "ignored".into()),
                ],
                Vec::new(),
            )
        } else {
            HttpReply::response(
                "200 OK",
                vec![
                    ("ETag", ETAG.into()),
                    ("Last-Modified", LAST_MODIFIED.into()),
                    ("Cache-Control", "max-age=0".into()),
                    ("Cache-Control", "must-revalidate".into()),
                    ("Content-Type", "text/html".into()),
                    ("Content-Encoding", "gzip".into()),
                    ("X-Stored", "retained".into()),
                ],
                encoded.clone(),
            )
        }
    });
    let session = session();
    let request = request(
        &session,
        &server.url("/data?q=cache#issued"),
        "https://top.invalid/",
    );
    let key = HttpCacheKey::for_request(&request).unwrap();
    let cache = SharedCache::default();
    let events = collect(|cancel, callback| {
        fetch_stream(request.clone(), ResourceKind::Html, cancel, callback).unwrap();
    });
    assert!(!success(&events, OLD).was_revalidated());
    assert_eq!(
        cache.lock().unwrap().store(
            key.clone(),
            request.headers(),
            events.last().unwrap(),
            OLD,
            CacheTimes {
                stored_at: UNIX_EPOCH,
                request_time: None,
                response_time: None
            },
        ),
        CacheStorageDecision::Stored,
    );
    let now = session.advance_clock(Duration::from_secs(20)).unwrap();
    let events = collect(|cancel, callback| {
        fetch_stream_revalidating(
            request.clone(),
            ResourceKind::Html,
            Arc::clone(&cache),
            cancel,
            callback,
        )
        .unwrap();
    });
    let result = success(&events, OLD);
    assert!(result.was_revalidated());
    assert_eq!(
        result
            .response_url()
            .unwrap()
            .as_ref()
            .unwrap()
            .url
            .retrieval_key(),
        request.transport_target()
    );
    assert_eq!(result.status_code(), Some(200));
    assert_eq!(
        result.declared_content_length(),
        crate::DeclaredContentLength::Value(wire_len)
    );
    assert_eq!(
        result.headers().values("content-type").next(),
        Some(b"text/html".as_slice())
    );
    assert_eq!(
        result.headers().values("content-encoding").next(),
        Some(b"gzip".as_slice())
    );
    assert_eq!(
        result.headers().values("x-stored").next(),
        Some(b"retained".as_slice())
    );
    assert!(result.headers().values("x-304-only").next().is_none());
    assert_eq!(
        result.headers().values("cache-control").collect::<Vec<_>>(),
        [b"public".as_slice(), b"max-age=90".as_slice()]
    );
    let cache = cache.lock().unwrap();
    let CacheLookup::Hit {
        entry,
        freshness,
        vary_fields_matched,
    } = cache.lookup(&key, request.headers(), now)
    else {
        panic!("updated entry expected");
    };
    assert_eq!(entry.times().stored_at, now);
    assert_eq!(entry.headers(), result.headers());
    assert_eq!(entry.body(), OLD);
    assert_eq!(freshness.current_age, Duration::from_secs(3));
    assert_eq!(freshness.state, FreshnessState::Fresh);
    assert_eq!(vary_fields_matched, 1);
    assert!(matches!(
        cache.lookup(&key, &fields(&[("accept-language", "de")]), now),
        CacheLookup::Miss(CacheMissReason::VaryMismatch {
            field: "accept-language"
        })
    ));
}

#[test]
fn at5_full_200_replaces_only_after_complete_and_invalidates_if_unstorable() {
    for (control, over_limit) in [
        ("max-age=60", false),
        ("no-store", false),
        ("max-age=60", true),
    ] {
        let request = request(&session(), URL, "https://top.invalid/");
        let cache = SharedCache::default();
        seed(&cache, &request, fields(&[STALE, ("etag", ETAG)]), OLD);
        let payload = if over_limit {
            vec![b'x'; MAX_CACHE_BODY_BYTES + 1]
        } else {
            NEW.to_vec()
        };
        let expected = payload.clone();
        let events = run(
            &cache,
            &request,
            [Box::new(move |attempt: &FetchRequest| {
                validators(attempt, Some(ETAG), None);
                reply(
                    attempt,
                    200,
                    &[("cache-control", control), ("etag", "\"replacement\"")],
                    &payload,
                )
            }) as Step],
        );
        assert!(!success(&events, &expected).was_revalidated());
        let key = HttpCacheKey::for_request(&request).unwrap();
        match cache
            .lock()
            .unwrap()
            .lookup(&key, request.headers(), UNIX_EPOCH)
        {
            CacheLookup::Hit {
                entry, freshness, ..
            } => {
                assert!(!over_limit && control != "no-store");
                assert_eq!(entry.body(), NEW);
                assert_eq!(entry.etag(), Some(b"\"replacement\"".as_slice()));
                assert_eq!(freshness.state, FreshnessState::Fresh);
            }
            CacheLookup::Miss(CacheMissReason::NoEntry) => {
                assert!(over_limit || control == "no-store")
            }
            other => panic!("unexpected cache decision: {other:?}"),
        }
    }
}

#[test]
fn at5_network_and_body_errors_do_not_serve_or_replace_stale_bytes() {
    for expected in [NetworkErrorKind::Timeout, NetworkErrorKind::Read] {
        let request = request(&session(), URL, "https://top.invalid/");
        let cache = SharedCache::default();
        seed(&cache, &request, fields(&[STALE, ("etag", ETAG)]), OLD);
        let events = run(
            &cache,
            &request,
            [Box::new(move |attempt: &FetchRequest| {
                validators(attempt, Some(ETAG), None);
                let mut builder = FakeNetworkBuilder::new();
                if expected == NetworkErrorKind::Timeout {
                    builder
                        .register_network_error(attempt.current_url(), attempt.method(), expected)
                        .unwrap();
                } else {
                    let response = FakeResponse::new(
                        HttpStatus::try_from(200).unwrap(),
                        fields(&[("cache-control", "max-age=60")]),
                        NEW.to_vec(),
                        Some(attempt.transport_target().as_str().into()),
                    )
                    .with_read_failure_after(3)
                    .unwrap();
                    builder
                        .register_response(attempt.current_url(), attempt.method(), response)
                        .unwrap();
                }
                builder.build()
            }) as Step],
        );
        assert!(
            matches!(events.last(), Some(NetEvent::Error { error_kind, .. }) if *error_kind == expected)
        );
        assert!(!events.iter().any(
            |event| matches!(event, NetEvent::Chunk { chunk, .. } if !NEW.starts_with(chunk))
        ));
        if expected == NetworkErrorKind::Timeout {
            assert_eq!(events.len(), 1);
        }
        let cache = cache.lock().unwrap();
        let key = HttpCacheKey::for_request(&request).unwrap();
        assert!(matches!(cache.lookup(&key, request.headers(), UNIX_EPOCH),
            CacheLookup::Hit { entry, freshness, .. } if entry.body() == OLD
                && freshness.state == FreshnessState::Stale(StaleReason::Expired)));
    }
}

#[test]
fn at5_without_a_usable_validator_fetches_unconditionally() {
    for etag in [
        None,
        Some(b"invalid".as_slice()),
        Some(b"\"\xff\"".as_slice()),
    ] {
        let request = request(&session(), URL, "https://top.invalid/");
        let cache = SharedCache::default();
        let mut headers = fields(&[STALE]);
        if let Some(etag) = etag {
            headers.append("etag", etag).unwrap();
        }
        seed(&cache, &request, headers, OLD);
        let events = run(
            &cache,
            &request,
            [Box::new(|attempt: &FetchRequest| {
                validators(attempt, None, None);
                reply(attempt, 200, &[("cache-control", "max-age=60")], NEW)
            }) as Step],
        );
        assert!(!success(&events, NEW).was_revalidated());
        let cache = cache.lock().unwrap();
        let key = HttpCacheKey::for_request(&request).unwrap();
        assert!(matches!(cache.lookup(&key, request.headers(), UNIX_EPOCH),
            CacheLookup::Hit { entry, .. } if entry.body() == NEW));
    }
}

#[test]
fn at5_partitioned_match_leaves_the_other_partition_untouched() {
    let session = session();
    let first = request(&session, URL, "https://first.invalid/");
    let second = request(&session, URL, "https://second.invalid/");
    let missing = request(&session, URL, "https://third.invalid/");
    let cache = SharedCache::default();
    seed(&cache, &first, fields(&[STALE, ("etag", ETAG)]), OLD);
    seed(
        &cache,
        &second,
        fields(&[STALE, ("etag", "\"other\"")]),
        b"other partition",
    );
    session.advance_clock(Duration::from_secs(10)).unwrap();
    let events = run(
        &cache,
        &first,
        [Box::new(|attempt: &FetchRequest| {
            validators(attempt, Some(ETAG), None);
            reply(
                attempt,
                304,
                &[("etag", ETAG), ("cache-control", "max-age=60")],
                b"",
            )
        }) as Step],
    );
    assert!(success(&events, OLD).was_revalidated());
    for candidate in [&missing, &first] {
        let events = run(
            &cache,
            candidate,
            [Box::new(|attempt: &FetchRequest| {
                validators(attempt, None, None);
                reply(attempt, 200, &[], NEW)
            }) as Step],
        );
        assert!(!success(&events, NEW).was_revalidated());
    }
    let now = session.capture().now();
    let cache = cache.lock().unwrap();
    for (request, bytes, tag, freshness_state) in [
        (first, OLD, ETAG, FreshnessState::Fresh),
        (
            second,
            b"other partition".as_slice(),
            "\"other\"",
            FreshnessState::Stale(StaleReason::Expired),
        ),
    ] {
        let CacheLookup::Hit {
            entry, freshness, ..
        } = cache.lookup(
            &HttpCacheKey::for_request(&request).unwrap(),
            request.headers(),
            now,
        )
        else {
            panic!("isolated partition should retain its entry");
        };
        assert_eq!(entry.body(), bytes);
        assert_eq!(entry.etag(), Some(tag.as_bytes()));
        assert_eq!(freshness.state, freshness_state);
    }
    assert!(matches!(
        cache.lookup(
            &HttpCacheKey::for_request(&missing).unwrap(),
            missing.headers(),
            now
        ),
        CacheLookup::Miss(CacheMissReason::NoEntry)
    ));
}

#[test]
fn at5_retries_an_unusable_304_once_without_leaking_cached_bytes() {
    for (header, expected_retained) in [
        (("etag", "\"mismatch\""), true),
        (("cache-control", "no-store"), false),
        (("vary", "*"), false),
        (("connection", "ETag"), true),
    ] {
        let request = request(&session(), URL, "https://top.invalid/");
        let cache = SharedCache::default();
        seed(&cache, &request, fields(&[STALE, ("etag", ETAG)]), OLD);
        let events = run(
            &cache,
            &request,
            [
                Box::new(move |attempt: &FetchRequest| {
                    validators(attempt, Some(ETAG), None);
                    let mut headers = vec![header];
                    if header.0 != "etag" {
                        headers.push(("etag", ETAG));
                    }
                    reply(attempt, 304, &headers, b"")
                }) as Step,
                Box::new(|attempt: &FetchRequest| {
                    validators(attempt, None, None);
                    reply(attempt, 503, &[], NEW)
                }) as Step,
            ],
        );
        assert_eq!(success(&events, NEW).status_code(), Some(503));
        let cache = cache.lock().unwrap();
        let key = HttpCacheKey::for_request(&request).unwrap();
        assert_eq!(
            matches!(
                cache.lookup(&key, request.headers(), UNIX_EPOCH),
                CacheLookup::Hit { .. }
            ),
            expected_retained
        );
    }
}

#[test]
fn at5_drops_validators_at_a_redirect_boundary() {
    let request = request(&session(), URL, "https://top.invalid/");
    let cache = SharedCache::default();
    seed(&cache, &request, fields(&[STALE, ("etag", ETAG)]), OLD);
    let events = run(
        &cache,
        &request,
        [
            Box::new(|attempt: &FetchRequest| {
                validators(attempt, Some(ETAG), None);
                reply(
                    attempt,
                    302,
                    &[("location", "https://redirect.invalid/new")],
                    b"",
                )
            }) as Step,
            Box::new(|attempt: &FetchRequest| {
                validators(attempt, None, None);
                assert_eq!(
                    attempt.current_url().as_str(),
                    "https://redirect.invalid/new#issued"
                );
                // A standalone 304 at a different target is never a cache refresh.
                reply(attempt, 304, &[("etag", ETAG)], b"")
            }) as Step,
        ],
    );
    let result = success(&events, b"");
    assert_eq!(result.status_code(), Some(304));
    assert_eq!(result.redirect_chain().len(), 1);
    assert!(!result.was_revalidated());
    let cache = cache.lock().unwrap();
    let key = HttpCacheKey::for_request(&request).unwrap();
    assert!(matches!(cache.lookup(&key, request.headers(), UNIX_EPOCH),
        CacheLookup::Hit { entry, freshness, .. } if entry.body() == OLD
            && freshness.state == FreshnessState::Stale(StaleReason::Expired)));
}

#[test]
fn at5_in_flight_validation_cannot_overwrite_a_newer_entry() {
    for status in [304, 200] {
        let request = request(&session(), URL, "https://top.invalid/");
        let cache = SharedCache::default();
        seed(&cache, &request, fields(&[STALE, ("etag", ETAG)]), OLD);
        let other_writer = Arc::clone(&cache);
        let original = request.clone();
        let events = run(
            &cache,
            &request,
            [Box::new(move |attempt: &FetchRequest| {
                validators(attempt, Some(ETAG), None);
                seed(
                    &other_writer,
                    &original,
                    fields(&[("cache-control", "max-age=30"), ("etag", "\"current\"")]),
                    b"current representation",
                );
                reply(
                    attempt,
                    status,
                    &[("etag", ETAG), ("cache-control", "max-age=60")],
                    NEW,
                )
            }) as Step],
        );
        assert_eq!(
            success(&events, if status == 304 { OLD } else { NEW }).was_revalidated(),
            status == 304
        );
        let cache = cache.lock().unwrap();
        let key = HttpCacheKey::for_request(&request).unwrap();
        assert!(matches!(cache.lookup(&key, request.headers(), UNIX_EPOCH),
            CacheLookup::Hit { entry, .. } if entry.body() == b"current representation"
                && entry.etag() == Some(b"\"current\"".as_slice())));
    }
}

#[test]
fn at5_replacement_and_revocation_supersede_a_metadata_only_refresh() {
    for revoke in [false, true] {
        let request = request(&session(), URL, "https://top.invalid/");
        let cache = SharedCache::default();
        seed(&cache, &request, fields(&[STALE, ("etag", ETAG)]), OLD);
        let other_writer = Arc::clone(&cache);
        let original = request.clone();
        let mut steps = vec![Box::new(move |attempt: &FetchRequest| {
            validators(attempt, Some(ETAG), None);
            let refreshed = run(
                &other_writer,
                &original,
                [Box::new(|attempt: &FetchRequest| {
                    validators(attempt, Some(ETAG), None);
                    reply(
                        attempt,
                        304,
                        &[("etag", ETAG), ("cache-control", "max-age=90")],
                        b"",
                    )
                }) as Step],
            );
            assert!(success(&refreshed, OLD).was_revalidated());
            if revoke {
                reply(
                    attempt,
                    304,
                    &[("etag", ETAG), ("cache-control", "no-store")],
                    b"",
                )
            } else {
                reply(attempt, 200, &[("cache-control", "max-age=60")], NEW)
            }
        }) as Step];
        if revoke {
            steps.push(Box::new(|attempt| {
                validators(attempt, None, None);
                reply(attempt, 503, &[], NEW)
            }));
        }
        let events = run(&cache, &request, steps);
        assert_eq!(
            success(&events, NEW).status_code(),
            Some(if revoke { 503 } else { 200 })
        );
        let cache = cache.lock().unwrap();
        let key = HttpCacheKey::for_request(&request).unwrap();
        let lookup = cache.lookup(&key, request.headers(), UNIX_EPOCH);
        if revoke {
            assert!(matches!(
                lookup,
                CacheLookup::Miss(CacheMissReason::NoEntry)
            ));
        } else {
            assert!(matches!(lookup, CacheLookup::Hit { entry, .. } if entry.body() == NEW));
        }
    }
}

mod cache_modes;
